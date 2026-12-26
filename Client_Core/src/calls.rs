//! Call events are ephemeral and ordered. Never persist SDP or candidates in the account stream.
use crate::{ensure, pb, valid_uuid, Client, Input, Output, Result, Status};
use pb::{call_event::Update, signal::Content, CallEvent, CallKind, CallState};
use std::collections::VecDeque;

const MAX_PENDING: usize = 128;
const MAX_SEQUENCE: u64 = 256;

fn valid_signal(signal: &pb::Signal) -> bool {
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
pub(crate) struct PendingCalls(VecDeque<CallEvent>);

impl PendingCalls {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, event: CallEvent) -> Result<()> {
        if self.0.len() >= MAX_PENDING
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
        self.0.push_back(event);
        Ok(())
    }
}

impl Client {
    pub fn watch_calls(&mut self, enabled: bool) -> Result<()> {
        ensure(self.id > 0)?;
        match self.call(Input::WatchCalls(pb::WatchCallsRequest { enabled }))? {
            Output::WatchCalls(_) => {
                if !enabled {
                    self.link.calls.0.clear();
                }
                Ok(())
            }
            _ => Err(Status::Protocol),
        }
    }

    pub fn start_call(&mut self, id: &[u8], peer: i32, kind: CallKind) -> Result<CallState> {
        ensure(
            self.id > 0
                && peer > 0
                && self.id != peer
                && valid_uuid(id)
                && kind != CallKind::Unspecified,
        )?;
        match self.call(Input::StartCall(pb::StartCallRequest {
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
            self.id > 0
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
        match self.call(Input::ChangeCall(pb::ChangeCallRequest {
            call_id: id.into(),
            operation_id: operation.into(),
            state: state as i32,
        }))? {
            Output::ChangeCall(reply) if reply.state() != CallState::Unspecified => {
                Ok(reply.state())
            }
            _ => Err(Status::Protocol),
        }
    }

    pub fn send_signal(&mut self, signal: pb::Signal) -> Result<()> {
        ensure(self.id > 0 && valid_uuid(&signal.call_id) && valid_signal(&signal))?;
        match self.call(Input::SendSignal(pb::SendSignalRequest {
            signal: Some(signal),
        }))? {
            Output::SendSignal(_) => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn take_call_event(&mut self) -> Option<CallEvent> {
        self.link.calls.0.pop_front()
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
        assert_eq!(queue.0.pop_front(), Some(first));
    }

    #[test]
    fn validate_nested_signal_identity_sequence_and_size() {
        let mut item = event();
        let mut queue = PendingCalls::default();
        let mut signal = pb::Signal {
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
