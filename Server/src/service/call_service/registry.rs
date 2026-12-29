//! Live signaling is process-local. Only terminal call metadata can leave the registry.
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};

use ripple_wire::rl::{
    self, call_event::Update, signal::Content, CallKind, CallState as State, ErrorCode,
};
use tokio::{sync::Notify, time::Instant};
use uuid::Uuid;

use super::{records::Finished, Identity, Owner, Result, SessionKey};
use crate::common::clock::unix_millis;

const RING_TIMEOUT: Duration = Duration::from_secs(45);
const SETUP_TIMEOUT: Duration = Duration::from_secs(45);
const RETRY_WINDOW: Duration = Duration::from_secs(120);
const MAX_RECENT: usize = 1024;
const MAX_QUEUE: usize = 128;
const MAX_SEQUENCE: u64 = 256;

#[derive(Default)]
pub(super) struct Registry {
    generation: u64,
    online: HashMap<SessionKey, Listener>,
    active: HashMap<Uuid, Call>,
    // Preserve retry semantics briefly without keeping media signaling.
    recent: VecDeque<(Instant, Uuid, Call)>,
    // Expiry and disconnect may run on Tokio's I/O thread. Never touch MySQL here.
    pub(super) pending: VecDeque<Finished>,
    pub(super) records_ready: Arc<Notify>,
}

struct Listener {
    owner: Owner,
    session: Vec<u8>,
    wake: Arc<Notify>,
    queue: VecDeque<rl::CallEvent>,
}

struct Call {
    participants: [Owner; 2],
    // While ringing only, both supported platforms can race to answer.
    alternate: Option<Owner>,
    kind: CallKind,
    state: State,
    started_at: i64,
    accepted_at: Option<Instant>,
    finished: Option<Finished>,
    deadline: Option<Instant>,
    next: [u64; 2],
    sdp: [bool; 2],
    // At most one acceptance and one terminal action can succeed.
    actions: Vec<(Uuid, Owner, State)>,
}

impl Call {
    fn index(&self, owner: Owner) -> Result<usize> {
        if self.alternate == Some(owner) {
            return Ok(1);
        }
        self.participants
            .iter()
            .position(|p| *p == owner)
            .ok_or_else(|| {
                if self.includes(owner.key.user_id) {
                    ErrorCode::CallEnded
                } else {
                    ErrorCode::PermissionDenied
                }
            })
    }

    fn includes(&self, user: i32) -> bool {
        self.participants
            .iter()
            .any(|owner| owner.key.user_id == user)
    }

    fn receivers(&self) -> impl Iterator<Item = Owner> {
        std::iter::once(self.participants[1]).chain(self.alternate)
    }

    fn event(&self, id: Uuid, sender: usize, update: Update) -> rl::CallEvent {
        rl::CallEvent {
            call_id: id.as_bytes().to_vec(),
            peer_id: self.participants[sender].key.user_id,
            kind: self.kind as i32,
            update: Some(update),
            ice: None,
        }
    }
}

impl Listener {
    fn push(&mut self, event: rl::CallEvent) {
        self.queue.push_back(event);
        self.wake.notify_one();
    }
}

impl Registry {
    pub(super) fn online(&self, owner: Owner) -> bool {
        self.online
            .get(&owner.key)
            .is_some_and(|s| s.owner == owner)
    }

    pub(super) fn connect(&mut self, identity: &Identity, wake: Arc<Notify>) -> Owner {
        let key = identity.key;
        if let Some(old) = self.online.get(&key) {
            self.disconnect(old.owner);
        }
        self.generation += 1;
        let owner = Owner {
            key,
            generation: self.generation,
        };
        self.online.insert(
            key,
            Listener {
                owner,
                wake,
                session: identity.session_id.clone(),
                queue: VecDeque::new(),
            },
        );
        owner
    }

    pub(super) fn credentials_changed(&mut self, identity: &Identity, signed_out: bool) {
        if let Some(listener) = self.online.get(&identity.key) {
            if (listener.session == identity.session_id) == signed_out {
                self.disconnect(listener.owner);
            }
        }
    }

    pub(super) fn disconnect(&mut self, owner: Owner) {
        if !self.online(owner) {
            return;
        }
        self.online.remove(&owner.key);
        if let Some((&id, call)) = self.active.iter_mut().find(|(_, c)| c.index(owner).is_ok()) {
            if call.alternate == Some(owner) {
                call.alternate = None;
                return;
            }
            if call.participants[1] == owner {
                if let Some(other) = call.alternate.take() {
                    call.participants[1] = other;
                    return;
                }
            }
            let state = match (call.state, call.participants[0] == owner) {
                (State::Ringing, true) => State::Cancelled,
                (State::Ringing, false) => State::Missed,
                _ => State::Ended,
            };
            if let Some(record) = self.finish(id, state, Some(owner)) {
                self.defer(record);
            }
        }
    }

    pub(super) fn defer(&mut self, record: Finished) {
        if !self
            .pending
            .iter()
            .any(|r| r.details.call_id == record.details.call_id)
        {
            self.pending.push_back(record);
            self.records_ready.notify_one();
        }
    }

    fn finish(&mut self, id: Uuid, state: State, origin: Option<Owner>) -> Option<Finished> {
        let mut call = self.active.remove(&id)?;
        call.state = state;
        let record = Finished {
            caller: call.participants[0].key.user_id,
            callee: call.participants[1].key.user_id,
            ended_at: unix_millis().max(call.started_at),
            details: rl::CallRecord {
                call_id: id.as_bytes().to_vec(),
                kind: call.kind as i32,
                result: state as i32,
                started_at: call.started_at,
                // Measure the accepted interval with a monotonic clock. Ringing does not count.
                duration_ms: call
                    .accepted_at
                    .map_or(0, |at| at.elapsed().as_millis() as u64),
            },
        };
        call.finished = Some(record.clone());
        for owner in std::iter::once(call.participants[0]).chain(call.receivers()) {
            if let Some(endpoint) = self.online.get_mut(&owner.key).filter(|e| e.owner == owner) {
                // Never deliver a stale offer, candidate or ring after teardown.
                endpoint
                    .queue
                    .retain(|event| event.call_id != id.as_bytes());
                if Some(owner) != origin {
                    let peer = usize::from(owner == call.participants[0]);
                    endpoint.push(call.event(id, peer, Update::State(state as i32)));
                }
            }
        }
        if self.recent.len() == MAX_RECENT {
            self.recent.pop_front();
        }
        self.recent
            .push_back((Instant::now() + RETRY_WINDOW, id, call));
        Some(record)
    }

    pub(super) fn expire(&mut self, id: Uuid, now: Instant) {
        if let Some(call) = self.active.get(&id) {
            if call.deadline.is_some_and(|expiry| expiry <= now) {
                let state = if call.state == State::Ringing {
                    State::Missed
                } else {
                    State::Ended
                };
                if let Some(record) = self.finish(id, state, None) {
                    self.defer(record);
                }
            }
        }
    }

    fn lookup(&mut self, id: Uuid) -> Option<&Call> {
        let now = Instant::now();
        self.expire(id, now);
        while self
            .recent
            .front()
            .is_some_and(|(expiry, _, _)| *expiry <= now)
        {
            self.recent.pop_front();
        }
        self.active.get(&id).or_else(|| {
            self.recent
                .iter()
                .rev()
                .find_map(|(_, old, call)| (*old == id).then_some(call))
        })
    }

    pub(super) fn accepted(&self, owner: Owner, id: Uuid) -> bool {
        self.active
            .get(&id)
            .is_some_and(|call| call.state == State::Accepted && call.participants.contains(&owner))
    }

    pub(super) fn peer(&mut self, owner: Owner, id: Uuid) -> Result<i32> {
        if !self.online(owner) {
            return Err(ErrorCode::PermissionDenied);
        }
        let call = self.lookup(id).ok_or(ErrorCode::CallEnded)?;
        Ok(call.participants[1 - call.index(owner)?].key.user_id)
    }

    pub(super) fn start(
        &mut self,
        owner: Owner,
        id: Uuid,
        peer: i32,
        kind: CallKind,
    ) -> Result<State> {
        if !self.online(owner) {
            return Err(ErrorCode::PermissionDenied);
        }
        if let Some(call) = self.lookup(id) {
            if call.participants[0] != owner {
                return Err(ErrorCode::PermissionDenied);
            }
            if call.kind != kind || call.participants[1].key.user_id != peer {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok(call.state);
        }
        for user in [owner.key.user_id, peer] {
            if let Some((&id, _)) = self.active.iter().find(|(_, call)| call.includes(user)) {
                self.expire(id, Instant::now());
                if self.active.contains_key(&id) {
                    return Err(ErrorCode::CallBusy);
                }
            }
        }
        // Reserve space for an automatic teardown before issuing any ring notifications.
        if self.pending.len() + self.active.len() >= MAX_RECENT {
            return Err(ErrorCode::RateLimited);
        }
        let mut receivers = self
            .online
            .values()
            .filter(|e| e.owner.key.user_id == peer)
            .map(|e| e.owner);
        let call = Call {
            participants: [owner, receivers.next().ok_or(ErrorCode::PeerOffline)?],
            alternate: receivers.next(),
            kind,
            state: State::Ringing,
            started_at: unix_millis(),
            accepted_at: None,
            finished: None,
            deadline: Some(Instant::now() + RING_TIMEOUT),
            next: [1, 1],
            sdp: [false; 2],
            actions: Vec::new(),
        };
        if std::iter::once(owner)
            .chain(call.receivers())
            .any(|o| self.online[&o.key].queue.len() >= MAX_QUEUE - 1)
        {
            return Err(ErrorCode::RateLimited);
        }
        for receiver in call.receivers() {
            let endpoint = self
                .online
                .get_mut(&receiver.key)
                .ok_or(ErrorCode::PeerOffline)?;
            endpoint.push(call.event(id, 0, Update::State(State::Ringing as i32)));
        }
        self.active.insert(id, call);
        Ok(State::Ringing)
    }

    pub(super) fn change(
        &mut self,
        owner: Owner,
        id: Uuid,
        operation: Uuid,
        state: State,
    ) -> Result<Option<Finished>> {
        let call = self.lookup(id).ok_or(ErrorCode::CallEnded)?;
        let side = call.index(owner)?;
        if let Some((_, actor, result)) = call.actions.iter().find(|(op, _, _)| *op == operation) {
            return if owner == *actor && state == *result {
                Ok(if state == State::Accepted {
                    None
                } else {
                    call.finished.clone()
                })
            } else {
                Err(ErrorCode::IdempotencyMismatch)
            };
        }
        let call = self.active.get_mut(&id).ok_or(ErrorCode::CallEnded)?;
        match (call.state, side, state) {
            (State::Ringing, 1, State::Accepted | State::Rejected)
            | (State::Ringing, 0, State::Cancelled)
            | (State::Accepted, _, State::Ended) => {}
            _ => return Err(ErrorCode::Conflict),
        }
        call.actions.push((operation, owner, state));
        if state == State::Accepted {
            call.state = state;
            call.accepted_at = Some(Instant::now());
            call.deadline = Some(Instant::now() + SETUP_TIMEOUT);
            if let Some(second) = call.alternate.take() {
                let loser = if second == owner {
                    call.participants[1]
                } else {
                    second
                };
                call.participants[1] = owner;
                if let Some(listener) = self.online.get_mut(&loser.key) {
                    listener
                        .queue
                        .retain(|event| event.call_id != id.as_bytes());
                    listener.push(call.event(id, 0, Update::State(State::Ended as i32)));
                }
            }
            let caller = self
                .online
                .get_mut(&call.participants[0].key)
                .ok_or(ErrorCode::PeerOffline)?;
            caller.push(call.event(id, 1, Update::State(state as i32)));
            Ok(None)
        } else {
            Ok(self.finish(id, state, Some(owner)))
        }
    }

    pub(super) fn signal(&mut self, owner: Owner, id: Uuid, signal: rl::Signal) -> Result<()> {
        self.expire(id, Instant::now());
        let call = self.active.get_mut(&id).ok_or(ErrorCode::CallEnded)?;
        let side = call.index(owner)?;
        if call.state != State::Accepted || signal.sequence != call.next[side] {
            return Err(ErrorCode::Conflict);
        }
        let recipient = self
            .online
            .get_mut(&call.participants[1 - side].key)
            .ok_or(ErrorCode::PeerOffline)?;
        if signal.sequence > MAX_SEQUENCE || recipient.queue.len() >= MAX_QUEUE {
            return Err(ErrorCode::RateLimited);
        }
        match (&signal.content, side) {
            (Some(Content::OfferSdp(_)), 0) if !call.sdp[0] => call.sdp[0] = true,
            (Some(Content::AnswerSdp(_)), 1) if call.sdp[0] && !call.sdp[1] => {
                call.sdp[1] = true;
                call.deadline = None;
            }
            (Some(Content::Candidate(_)), _) => {}
            _ => return Err(ErrorCode::Conflict),
        }
        call.next[side] += 1;
        recipient.push(call.event(id, side, Update::Signal(signal)));
        Ok(())
    }

    // A deadline on each connection avoids detached tasks and stale timers on redial.
    pub(super) fn next(&mut self, owner: Owner) -> std::result::Result<i32, Option<Instant>> {
        if !self.online(owner) {
            return Err(None);
        }
        let id = self
            .active
            .iter()
            .find_map(|(&id, call)| call.index(owner).ok().map(|_| id));
        if let Some(id) = id {
            self.expire(id, Instant::now());
        }
        if let Some(event) = self.online[&owner.key].queue.front() {
            return Ok(event.peer_id);
        }
        Err(id.and_then(|id| self.active.get(&id)?.deadline))
    }

    pub(super) fn pop(&mut self, owner: Owner, peer: i32) -> Option<rl::CallEvent> {
        if self.next(owner) != Ok(peer) {
            return None;
        }
        self.online.get_mut(&owner.key)?.queue.pop_front()
    }
}
