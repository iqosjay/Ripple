use ripple_wire::pb::{self, request::Payload as Request, ErrorCode};
use tokio::sync::watch;

use super::{online_registry::OnlineRegistry, DurableSessions, Identity, Session, SessionKey};
use crate::{common::valid_id, repository::session_repository::SessionRepository};

#[derive(Default)]
pub(crate) struct SessionManager {
    durable: Option<DurableSessions>,
    sessions: SessionRepository,
    online: OnlineRegistry,
}

impl SessionManager {
    pub(crate) fn persistent(store: DurableSessions) -> Self {
        Self {
            durable: Some(store),
            ..Self::default()
        }
    }

    pub(crate) fn login(
        &mut self,
        device: pb::Device,
        account: pb::Account,
    ) -> Result<(Identity, pb::Session), ErrorCode> {
        let user_id = account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id;
        let key = SessionKey {
            user_id,
            platform: device.platform,
        };
        let session = Session::new(device, account)?;
        if let Some(store) = &self.durable {
            if session.device.platform() == pb::Platform::Android {
                store.save(&session)?;
            }
        }
        let current = session.current.clone();
        let identity = Identity {
            key,
            session_id: current.session_id.clone(),
        };
        self.sessions.replace(key, session);
        self.online.revoke(key);
        Ok((identity, current))
    }

    pub(crate) fn authorize(&self, identity: &Identity) -> Result<i32, ErrorCode> {
        if self.sessions.current(identity)?.access_expired() {
            return Err(ErrorCode::Unauthenticated);
        }
        Ok(identity.key.user_id)
    }

    pub(crate) fn logout(&mut self, identity: &Identity) -> Result<(), ErrorCode> {
        if let Some(store) = &self.durable {
            self.sessions.current(identity)?;
            if identity.key.platform == pb::Platform::Android as i32 {
                store.logout(identity)?;
            }
        }
        self.sessions.remove(identity)?;
        self.online.revoke(identity.key);
        Ok(())
    }

    pub(crate) fn recover(
        &mut self,
        device: &pb::Device,
        bound: Option<&Identity>,
        request: &Request,
    ) -> Result<(Identity, pb::Session), ErrorCode> {
        if let Some(identity) = bound {
            self.sessions.current(identity)?;
        }
        if device.platform() != pb::Platform::Android {
            return Err(ErrorCode::UnsupportedMethod);
        }
        if let Request::RefreshSession(input) = request {
            if !valid_id(&input.operation_id) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        if let Some(store) = &self.durable {
            let session = store.recover(device, bound, request)?;
            let identity = session.identity()?;
            let current = session.current.clone();
            self.sessions.replace(identity.key, session);
            return Ok((identity, current));
        }
        // A bound connection cannot switch to another account during renewal.
        for (key, session) in self.sessions.for_device(device, bound.map(|id| id.key)) {
            match request {
                Request::ResumeSession(input) => {
                    if !session.accepts(&input.access_token) {
                        continue;
                    }
                }
                Request::RefreshSession(input) => match session.refresh(input) {
                    Ok(()) => {}
                    Err(ErrorCode::Unauthenticated) => continue,
                    Err(error) => return Err(error),
                },
                _ => return Err(ErrorCode::UnsupportedMethod),
            }
            let current = session.current.clone();
            return Ok((
                Identity {
                    key,
                    session_id: current.session_id.clone(),
                },
                current,
            ));
        }
        Err(ErrorCode::Unauthenticated)
    }

    pub(crate) fn subscribe(
        &mut self,
        identity: &Identity,
        cursor: usize,
    ) -> watch::Receiver<usize> {
        self.online.subscribe(identity.key, cursor)
    }

    pub(crate) fn notify(&self, recipients: &[i32], latest: usize) {
        self.online.notify(recipients, latest);
    }

    #[cfg(test)]
    pub(crate) fn session_mut(&mut self, key: SessionKey) -> &mut pb::Session {
        self.sessions.get_mut(key)
    }
}
