//! Transient per-connection state. Never mix it with durable events or draft sync.
use crate::{ensure, rl, AsyncClient, Client, Result, Status};
use rl::ChatAction;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncWrite};

const MAX_PENDING: usize = 256;
const MAX_HUMAN_MS: u32 = 6_000;
const MAX_BOT_MS: u32 = 115_000;

/// The receiver should expire this hint locally, even if the connection goes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatActionUpdate {
    pub peer_id: i32,
    pub action: ChatAction,
    pub remaining_ms: i32,
}

#[derive(Default)]
pub(crate) struct PendingActions {
    updates: BTreeMap<i32, (ChatAction, Instant)>,
    wake: bool,
}

impl PendingActions {
    pub fn record(&mut self, event: rl::RlEventChatAction) -> Result<()> {
        let action = ChatAction::try_from(event.action).map_err(|_| Status::Protocol)?;
        let valid = match action {
            ChatAction::Idle => event.peer_id > 0 && event.ttl_ms == 0,
            ChatAction::Thinking => event.peer_id == 1 && (1..=MAX_BOT_MS).contains(&event.ttl_ms),
            _ => event.peer_id > 1 && (1..=MAX_HUMAN_MS).contains(&event.ttl_ms),
        };
        if !valid {
            return Err(Status::Protocol);
        }
        if self.updates.len() >= MAX_PENDING && !self.updates.contains_key(&event.peer_id) {
            // A file transfer connection may never drain UI hints. Discard the earliest expiry.
            if let Some((&peer, _)) = self.updates.iter().min_by_key(|(_, (_, until))| *until) {
                self.updates.remove(&peer);
            }
        }
        let until = Instant::now() + Duration::from_millis(event.ttl_ms.into());
        self.updates.insert(event.peer_id, (action, until));
        self.wake = true;
        Ok(())
    }

    pub fn take_wake(&mut self) -> bool {
        std::mem::take(&mut self.wake)
    }

    fn drain(&mut self, now: Instant) -> Vec<ChatActionUpdate> {
        self.wake = false;
        std::mem::take(&mut self.updates)
            .into_iter()
            .map(|(peer_id, (action, until))| {
                let remaining_ms = until.saturating_duration_since(now).as_millis() as i32;
                ChatActionUpdate {
                    peer_id,
                    action: if remaining_ms > 0 {
                        action
                    } else {
                        ChatAction::Idle
                    },
                    remaining_ms,
                }
            })
            .collect()
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    pub async fn set_chat_action(&mut self, peer_id: i32, action: ChatAction) -> Result<()> {
        ensure(self.id > 1 && peer_id > 1 && peer_id != self.id && action != ChatAction::Thinking)?;
        self.invoke::<rl::rpc::SetChatAction>(rl::SetChatActionRequest {
            peer_id,
            action: action as i32,
        })
        .await?;
        Ok(())
    }

    pub fn take_chat_actions(&mut self) -> Vec<ChatActionUpdate> {
        self.link.actions.drain(Instant::now())
    }
}

impl Client {
    pub fn set_chat_action(&mut self, peer_id: i32, action: ChatAction) -> Result<()> {
        self.runtime
            .block_on(self.inner.set_chat_action(peer_id, action))
    }

    pub fn take_chat_actions(&mut self) -> Vec<ChatActionUpdate> {
        self.inner.take_chat_actions()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(peer_id: i32, action: ChatAction, ttl_ms: u32) -> rl::RlEventChatAction {
        rl::RlEventChatAction {
            peer_id,
            action: action as i32,
            ttl_ms,
        }
    }

    #[test]
    fn updates_coalesce_and_age_during_other_requests() {
        let mut p = PendingActions::default();
        p.record(event(8, ChatAction::Typing, 6_000)).unwrap();
        p.record(event(8, ChatAction::RecordingAudio, 6_000))
            .unwrap();
        p.record(event(9, ChatAction::RecordingVideo, 5_000))
            .unwrap();
        assert!(p.take_wake());
        assert!(!p.take_wake());
        let now = p.updates[&8].1 - Duration::from_millis(500);
        let rows = p.drain(now);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].remaining_ms, 500);
        assert_eq!(rows[0].action, ChatAction::RecordingAudio);
        assert_eq!(rows[1].action, ChatAction::Idle);
        assert!(p.drain(now).is_empty());
    }

    #[test]
    fn bounded_and_role_checked() {
        let mut p = PendingActions::default();
        for e in [
            event(1, ChatAction::Typing, 500),
            event(2, ChatAction::Thinking, 500),
            event(3, ChatAction::Idle, 100),
            event(2, ChatAction::RecordingVideo, 6001),
        ] {
            assert_eq!(p.record(e), Err(Status::Protocol));
        }
        for id in 2..400 {
            p.record(event(id, ChatAction::Typing, 6_000)).unwrap();
        }
        p.record(event(1, ChatAction::Thinking, 115_000)).unwrap();
        p.record(event(1, ChatAction::Idle, 0)).unwrap();
        assert_eq!(p.updates.len(), MAX_PENDING);
        assert_eq!(p.updates[&1].0, ChatAction::Idle);
    }
}
