//! Live signaling is scoped to one explicitly subscribed socket per platform.
//! A media upload can resume the same login without taking ownership of a call.
use std::{
    io,
    sync::{Arc, Mutex, MutexGuard},
};

use mysql::Pool;
use ripple_wire::rl::{
    self, event, request::Payload as Request, response::Payload as Response, signal::Content,
    CallKind, CallState, ErrorCode,
};
use tokio::sync::Notify;
use uuid::Uuid;

use super::conversation_service::PrivateChat;
use crate::{
    common::valid_id,
    repository::{database, mysql_messages::MysqlMessages},
    session::{DurableSessions, Identity, SessionKey},
};

mod records;
mod registry;
#[cfg(test)]
mod tests;
mod turn;

use registry::Registry;
type Result<T> = std::result::Result<T, ErrorCode>;

#[derive(Clone, Default)]
pub(super) struct Calls {
    registry: Arc<Mutex<Registry>>,
    turn: Option<Arc<turn::Turn>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Owner {
    key: SessionKey,
    generation: u64,
}

pub(super) struct Endpoint {
    owner: Owner,
    wake: Arc<Notify>,
    calls: Calls,
}

impl Calls {
    pub(super) fn load() -> io::Result<Self> {
        Ok(Self {
            turn: turn::Turn::load()?.map(Arc::new),
            ..Default::default()
        })
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn watch(
        &self,
        endpoint: &mut Option<Endpoint>,
        identity: &Identity,
        enabled: bool,
    ) -> Result<Response> {
        if !matches!(
            rl::Platform::try_from(identity.key.platform),
            Ok(rl::Platform::Android | rl::Platform::WindowsDesktop)
        ) || identity.key.user_id == super::bot::ID
        {
            return Err(ErrorCode::PermissionDenied);
        }
        if !enabled {
            *endpoint = None;
        } else if !endpoint
            .as_ref()
            .is_some_and(|e| self.registry().online(e.owner))
        {
            let wake = Arc::new(Notify::new());
            let owner = self.registry().connect(identity, wake.clone());
            *endpoint = Some(Endpoint {
                owner,
                wake,
                calls: self.clone(),
            });
        }
        Ok(Response::WatchCalls(rl::WatchCallsResponse {}))
    }

    // Another authenticated socket may replace or sign out the same login.
    pub(super) fn credentials_changed(&self, identity: &Identity, signed_out: bool) {
        self.registry().credentials_changed(identity, signed_out);
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.calls.registry().disconnect(self.owner);
    }
}

fn uuid(bytes: &[u8]) -> Result<Uuid> {
    if !valid_id(bytes) {
        return Err(ErrorCode::InvalidArgument);
    }
    Uuid::from_slice(bytes).map_err(|_| ErrorCode::InvalidArgument)
}

fn friends(pool: &Pool, user: i32, peer: i32) -> Result<()> {
    if peer == super::bot::ID {
        return Err(ErrorCode::PermissionDenied);
    }
    let chat = PrivateChat::new([user, peer]).map_err(|_| ErrorCode::InvalidArgument)?;
    MysqlMessages::friends(pool.clone(), chat).authorize(&mut database::connection(pool)?)
}

fn check_signal(signal: &rl::Signal) -> Result<()> {
    let valid = match &signal.content {
        Some(Content::OfferSdp(sdp) | Content::AnswerSdp(sdp)) => {
            sdp.len() <= 64 * 1024
                && !sdp.trim().is_empty()
                && !sdp
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
        }
        Some(Content::Candidate(ice)) => {
            ice.candidate.len() <= 4096
                && ice.sdp_mid.len() <= 256
                && !ice.candidate.trim().is_empty()
                && !ice
                    .candidate
                    .chars()
                    .chain(ice.sdp_mid.chars())
                    .any(char::is_control)
                && ice
                    .sdp_mline_index
                    .is_none_or(|line| line <= i32::MAX as u32)
        }
        None => false,
    };
    if !valid || signal.sequence == 0 {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

impl Endpoint {
    pub(super) fn request(
        &self,
        pool: &Pool,
        events: &super::change_events::ChangeEvents,
        request: Request,
    ) -> Result<Response> {
        // Never hold the shared registry lock over a database round trip. Mutations
        // validate the same call ID and socket generation again under the lock.
        self.dispatch(
            request,
            |peer| friends(pool, self.owner.key.user_id, peer),
            |record| match record.save(pool) {
                Ok(()) => {
                    events.publish(&[record.caller, record.callee]);
                    Ok(())
                }
                Err(error) => {
                    if error == ErrorCode::Unavailable {
                        self.calls.registry().defer(record);
                    }
                    Err(error)
                }
            },
        )
    }

    #[cfg(test)]
    fn handle(
        &self,
        request: Request,
        authorize: impl FnOnce(i32) -> Result<()>,
    ) -> Result<Response> {
        self.dispatch(request, authorize, |_| Ok(()))
    }

    fn dispatch(
        &self,
        request: Request,
        authorize: impl FnOnce(i32) -> Result<()>,
        save: impl FnOnce(records::Finished) -> Result<()>,
    ) -> Result<Response> {
        match request {
            Request::StartCall(input) => {
                let id = uuid(&input.call_id)?;
                let kind = input.kind();
                if kind == CallKind::Unspecified
                    || input.peer_id <= 0
                    || input.peer_id == self.owner.key.user_id
                {
                    return Err(ErrorCode::InvalidArgument);
                }
                if input.peer_id == super::bot::ID {
                    return Err(ErrorCode::PermissionDenied);
                }
                authorize(input.peer_id)?;
                let state = self
                    .calls
                    .registry()
                    .start(self.owner, id, input.peer_id, kind)?;
                Ok(Response::StartCall(rl::StartCallResponse {
                    state: state as i32,
                }))
            }
            Request::ChangeCall(input) => {
                let id = uuid(&input.call_id)?;
                let operation = uuid(&input.operation_id)?;
                let state = input.state();
                if !matches!(
                    state,
                    CallState::Accepted
                        | CallState::Rejected
                        | CallState::Cancelled
                        | CallState::Ended
                ) {
                    return Err(ErrorCode::InvalidArgument);
                }
                let peer = self.calls.registry().peer(self.owner, id)?;
                authorize(peer)?;
                let record = self
                    .calls
                    .registry()
                    .change(self.owner, id, operation, state)?;
                if let Some(record) = record {
                    save(record)?;
                }
                Ok(Response::ChangeCall(rl::ChangeCallResponse {
                    state: state as i32,
                    ice: self.ice(id, state),
                }))
            }
            Request::SendSignal(input) => {
                let signal = input.signal.ok_or(ErrorCode::InvalidArgument)?;
                let id = uuid(&signal.call_id)?;
                check_signal(&signal)?;
                let peer = self.calls.registry().peer(self.owner, id)?;
                authorize(peer)?;
                self.calls.registry().signal(self.owner, id, signal)?;
                Ok(Response::SendSignal(rl::SendSignalResponse {}))
            }
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }

    fn ice(&self, id: Uuid, state: CallState) -> Option<rl::CallIce> {
        let turn = self.calls.turn.as_ref()?;
        // A repeated Answer after hangup can acknowledge the action but must not mint a new credential.
        if state != CallState::Accepted || !self.calls.registry().accepted(self.owner, id) {
            return None;
        }
        Some(turn.issue(self.owner.key.user_id, id))
    }

    async fn wait(&self) -> i32 {
        loop {
            // Wait outside the lock. Notify retains a permit even if a request
            // arrives between checking the queue and polling notified().
            let next = self.calls.registry().next(self.owner);
            match next {
                Ok(peer) => return peer,
                Err(Some(deadline)) => {
                    tokio::select! {
                        _ = self.wake.notified() => {},
                        _ = tokio::time::sleep_until(deadline) => {},
                    }
                }
                Err(None) => self.wake.notified().await,
            }
        }
    }

    pub(super) async fn event(
        &self,
        service: &Arc<super::email_auth::EmailAuth>,
        identity: &Identity,
    ) -> io::Result<event::Payload> {
        loop {
            let peer = self.wait().await;
            let service = service.clone();
            let current = identity.clone();
            database::run(move || {
                authorize_event(service.sessions(), &current, peer)
                    .map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))
            })
            .await?;
            // A competing request may cancel this future during authorization.
            // Only dequeue on the same poll that returns the event to the writer.
            let pending = self.calls.registry().pop(self.owner, peer);
            if let Some(mut event) = pending {
                if let Some(rl::call_event::Update::State(raw)) = event.update {
                    if let (Ok(id), Ok(state)) =
                        (Uuid::from_slice(&event.call_id), CallState::try_from(raw))
                    {
                        event.ice = self.ice(id, state);
                    }
                }
                return Ok(event::Payload::Call(event));
            }
        }
    }
}

fn authorize_event(store: &DurableSessions, identity: &Identity, peer: i32) -> Result<()> {
    store.authorize(identity)?;
    friends(&store.pool, identity.key.user_id, peer)
}
