//! Call events are ephemeral and ordered. Never persist SDP or candidates in the account stream.
use crate::{ensure, rl, valid_uuid, Client, Input, Output, Result, Status};
use rl::{call_event::Update, signal::Content, CallEvent, CallKind, CallState};
use std::collections::VecDeque;

const MAX_PENDING: usize = 128;
const MAX_SEQUENCE: u64 = 256;

fn valid_signal(signal: &rl::Signal) -> bool {
    (1..=MAX_SEQUENCE).contains(&signal.sequence)
        && match &signal.content {
            Some(Content::OfferSdp(s) | Content::AnswerSdp(s)) => (1..=65536).contains(&s.len()),
            Some(Content::Candidate(c)) => {
                (1..=4096).contains(&c.candidate.len())
                    && c.sdp_mid.len() <= 256
                    && c.sdp_mline_index.is_none_or(|line| line <= i32::MAX as u32)
            }
            None => false,
        }
}

#[derive(Default)]
pub(crate) struct PendingCalls {
    queue: VecDeque<CallEvent>,
    ice: Option<(Vec<u8>, rl::CallIce)>,
}

impl PendingCalls {
    fn remember(&mut self, id: &[u8], ice: Option<rl::CallIce>) {
        // An invalid optional relay must not tear down the authenticated IM connection.
        self.ice = ice
            .filter(ripple_wire::ice::valid_config)
            .map(|config| (id.to_owned(), config));
    }

    fn take_ice(&mut self, id: &[u8]) -> Option<rl::CallIce> {
        if self.ice.as_ref().is_some_and(|(current, _)| current == id) {
            return self.ice.take().map(|(_, ice)| ice);
        }
        None
    }

    fn pop(&mut self) -> Option<CallEvent> {
        let mut event = self.queue.pop_front()?;
        if let Some(Update::State(state)) = event.update {
            if state == CallState::Accepted as i32 {
                self.remember(&event.call_id, event.ice.take());
            } else if state != CallState::Ringing as i32 {
                self.take_ice(&event.call_id);
            }
        }
        Some(event)
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn push(&mut self, event: CallEvent) -> Result<()> {
        if self.queue.len() >= MAX_PENDING
            || !valid_uuid(&event.call_id)
            || event.peer_id <= 0
            || event.kind() == CallKind::Unspecified
            || !match &event.update {
                Some(Update::State(state)) => {
                    matches!(CallState::try_from(*state), Ok(s) if s != CallState::Unspecified)
                }
                Some(Update::Signal(s)) => s.call_id == event.call_id && valid_signal(s),
                None => false,
            }
        {
            return Err(Status::Protocol);
        }
        self.queue.push_back(event);
        Ok(())
    }
}

impl Client {
    pub fn watch_calls(&mut self, enabled: bool) -> Result<()> {
        ensure(self.user_id() > 0)?;
        match self.call(Input::WatchCalls(rl::WatchCallsRequest { enabled }))? {
            Output::WatchCalls(_) => {
                if !enabled {
                    self.inner.link.calls = PendingCalls::default();
                }
                Ok(())
            }
            _ => Err(Status::Protocol),
        }
    }

    pub fn start_call(&mut self, id: &[u8], peer: i32, kind: CallKind) -> Result<CallState> {
        ensure(
            self.user_id() > 0
                && peer > 0
                && self.user_id() != peer
                && valid_uuid(id)
                && kind != CallKind::Unspecified,
        )?;
        match self.call(Input::StartCall(rl::StartCallRequest {
            call_id: id.into(),
            peer_id: peer,
            kind: kind as i32,
        }))? {
            Output::StartCall(reply) if reply.state() != CallState::Unspecified => {
                Ok(reply.state())
            }
            _ => Err(Status::Protocol),
        }
    }

    pub fn change_call(
        &mut self,
        id: &[u8],
        operation: &[u8],
        state: CallState,
    ) -> Result<CallState> {
        ensure(
            self.user_id() > 0
                && valid_uuid(id)
                && valid_uuid(operation)
                && matches!(
                    state,
                    CallState::Accepted
                        | CallState::Rejected
                        | CallState::Cancelled
                        | CallState::Ended
                ),
        )?;
        match self.call(Input::ChangeCall(rl::ChangeCallRequest {
            call_id: id.into(),
            operation_id: operation.into(),
            state: state as i32,
        }))? {
            Output::ChangeCall(reply) if reply.state() == state => {
                if state == CallState::Accepted {
                    self.inner.link.calls.remember(id, reply.ice);
                } else {
                    self.inner.link.calls.take_ice(id);
                }
                Ok(state)
            }
            _ => Err(Status::Protocol),
        }
    }

    pub fn send_signal(&mut self, signal: rl::Signal) -> Result<()> {
        ensure(self.user_id() > 0 && valid_uuid(&signal.call_id) && valid_signal(&signal))?;
        match self.call(Input::SendSignal(rl::SendSignalRequest {
            signal: Some(signal),
        }))? {
            Output::SendSignal(_) => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn take_call_event(&mut self) -> Option<CallEvent> {
        self.inner.link.calls.pop()
    }

    /// Consume the relay configuration once, only for the matching accepted call.
    pub fn take_call_ice(&mut self, id: &[u8]) -> Option<rl::CallIce> {
        self.inner.link.calls.take_ice(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> CallEvent {
        CallEvent {
            call_id: crate::operation(),
            peer_id: 77,
            kind: CallKind::Voice as i32,
            update: Some(Update::State(CallState::Ringing as i32)),
            ice: None,
        }
    }

    #[test]
    fn never_coalesce_or_overwrite_pending_call_events() {
        let mut queue = PendingCalls::default();
        let first = event();
        queue.push(first.clone()).unwrap();
        for _ in 1..MAX_PENDING {
            queue.push(event()).unwrap();
        }
        assert_eq!(queue.push(event()), Err(Status::Protocol));
        assert_eq!(queue.queue.pop_front(), Some(first));
    }

    #[test]
    fn relay_credentials_require_matching_acceptance_and_are_consumed_once() {
        let mut calls = PendingCalls::default();
        let mut item = event();
        let id = item.call_id.clone();
        item.ice = Some(rl::CallIce {
            urls: vec!["turn:example.org:3478".into()],
            username: "test".into(),
            credential: "fixture".into(),
        });
        item.update = Some(Update::State(CallState::Accepted as i32));
        calls.push(item.clone()).unwrap();
        assert!(calls.take_ice(&id).is_none());
        assert!(calls.pop().unwrap().ice.is_none());
        assert!(calls.take_ice(&crate::operation()).is_none());
        assert!(calls.take_ice(&id).is_some());
        assert!(calls.take_ice(&id).is_none());
        item.ice.as_mut().unwrap().urls[0] = "file://invalid".into();
        calls.push(item).unwrap();
        calls.pop().unwrap();
        assert!(calls.take_ice(&id).is_none());
    }

    #[test]
    fn validate_nested_signal_identity_sequence_and_size() {
        let mut item = event();
        let mut queue = PendingCalls::default();
        let mut signal = rl::Signal {
            call_id: crate::operation(),
            sequence: 1,
            content: Some(Content::AnswerSdp("v=0".into())),
        };
        item.update = Some(Update::Signal(signal.clone()));
        assert_eq!(queue.push(item.clone()), Err(Status::Protocol));
        signal.call_id = item.call_id.clone();
        item.update = Some(Update::Signal(signal.clone()));
        queue.push(item).unwrap();
        signal.sequence = 0;
        assert!(!valid_signal(&signal));
        signal.sequence = 2;
        signal.content = Some(Content::OfferSdp("a".repeat(65537)));
        assert!(!valid_signal(&signal));
    }
}
