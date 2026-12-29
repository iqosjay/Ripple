//! A wakeup only asks us to recheck the durable job. It cannot prove a model is running.
use super::{bot, event};
use crate::{
    common::clock::unix_millis,
    repository::{database, mysql_messages::Job},
    service::change_events::{ChangeEvents, ChangeWatch},
};
use mysql::Pool;
use ripple_wire::rl::{ChatAction, Event};
use std::{
    io,
    sync::atomic::{AtomicI64, Ordering},
};

pub(super) struct Thinking {
    changed: ChangeWatch,
    sent: AtomicI64,
}

impl Thinking {
    pub(super) fn subscribe(bot_changes: &ChangeEvents, uid: i32) -> Self {
        let changed = bot_changes.subscribe(uid);
        // A reconnect during generation should pick up the remaining time, never replay a result.
        changed.notify();
        Self {
            changed,
            sent: AtomicI64::new(0),
        }
    }

    pub(super) async fn next(&self, pool: &Pool, user: i32) -> io::Result<Event> {
        loop {
            let pending = self.changed.wait().await;
            let pool = pool.clone();
            let result = database::run(move || Ok(Job::pending(&pool, user))).await?;
            pending.consume();
            if let Some(update) = self.update(result.unwrap_or_default(), unix_millis()) {
                return Ok(update);
            }
        }
    }

    fn update(&self, pending: Option<(i64, i64)>, now: i64) -> Option<Event> {
        let (current, ttl) = match pending {
            Some((id, expiry)) if expiry > now => {
                (id, expiry.saturating_sub(now).min(Job::THINKING_MS) as u32)
            }
            _ => (0, 0),
        };
        if self.sent.swap(current, Ordering::Relaxed) == current {
            return None;
        }
        let action = if current == 0 {
            ChatAction::Idle
        } else {
            ChatAction::Thinking
        };
        Some(event(bot::ID, action, ttl))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_live_job_can_start_thinking_and_repeated_wakeups_do_not_extend_it() {
        let watch = Thinking::subscribe(&ChangeEvents::default(), 2);
        assert_eq!(watch.update(None, 100), None);
        assert_eq!(watch.update(Some((1, 100)), 100), None);
        assert_eq!(
            watch.update(Some((3, 500)), 100),
            Some(event(bot::ID, ChatAction::Thinking, 400))
        );
        assert_eq!(watch.update(Some((3, 500)), 200), None);
        assert_eq!(
            watch.update(Some((3, 500)), 500),
            Some(event(bot::ID, ChatAction::Idle, 0))
        );
        assert_eq!(
            watch.update(Some((4, i64::MAX)), 700),
            Some(event(bot::ID, ChatAction::Thinking, 115_000))
        );
        assert_eq!(
            watch.update(None, 800),
            Some(event(bot::ID, ChatAction::Idle, 0))
        );
        assert_eq!(watch.update(None, 900), None);
    }
}
