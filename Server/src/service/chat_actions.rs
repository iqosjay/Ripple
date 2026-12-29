//! Transient private activity belongs to a connection, never to a conversation log.
use super::{bot, change_events::ChangeEvents, conversation_service::PrivateChat};
use crate::{
    common::clock::unix_millis,
    repository::{database::connection, mysql_messages::MysqlMessages},
    session::Identity,
};
use mysql::Pool;
use ripple_wire::rl::{self, ChatAction, ErrorCode, Event};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

mod thinking;
use thinking::Thinking;

#[cfg(test)]
mod tests;

const HUMAN_TTL: Duration = Duration::from_secs(6);
const MAX_PENDING: usize = 64;
const BURST: u32 = 8;
const REFILL: Duration = Duration::from_millis(500);

#[derive(Default, Clone)]
pub(super) struct ChatActions(Arc<Mutex<Registry>>);

#[derive(Default)]
struct Registry {
    online: HashMap<i32, Vec<Endpoint>>,
}

struct Endpoint {
    identity: Identity,
    queue: Arc<Queue>,
    current: Option<Activity>,
}

#[derive(Clone, Copy)]
struct Activity {
    peer: i32,
    action: ChatAction,
    until: Instant,
}

#[derive(Default)]
struct Queue {
    pending: Mutex<VecDeque<i32>>,
    ready: Notify,
}

pub(super) struct Watch {
    actions: ChatActions,
    queue: Arc<Queue>,
    user: i32,
    expires_ms: i64,
    refill: Instant,
    thinking: Thinking,
}

pub(super) fn event(peer_id: i32, action: ChatAction, ttl_ms: u32) -> Event {
    Event::ChatAction(rl::RlEventChatAction {
        peer_id,
        action: action as i32,
        ttl_ms,
    })
}

impl Queue {
    // Keep one marker per peer and resolve the actual action just before sending it.
    fn notify(&self, peer: i32) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if !pending.contains(&peer) {
            if pending.len() == MAX_PENDING {
                pending.pop_front();
            }
            pending.push_back(peer);
            self.ready.notify_one();
        }
    }

    async fn next(&self) -> i32 {
        loop {
            if let Some(peer) = self
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
            {
                return peer;
            }
            self.ready.notified().await;
        }
    }
}

impl Registry {
    fn notify(&self, user: i32, peer: i32) {
        if let Some(targets) = self.online.get(&peer) {
            for target in targets {
                target.queue.notify(user);
            }
        }
    }

    fn update(&mut self, user: i32, queue: &Arc<Queue>, peer: i32, activity: Option<Activity>) {
        let Some(source) = self.online.get_mut(&user).and_then(|all| {
            all.iter_mut()
                .find(|source| Arc::ptr_eq(&source.queue, queue))
        }) else {
            return;
        };
        // A late idle for the previous chat must not clear a newer action.
        let old = source.current.filter(|a| a.until > Instant::now());
        if activity.is_none() && old.is_none_or(|a| a.peer != peer) {
            return;
        }
        source.current = activity;
        if let Some(previous) = old.filter(|a| a.peer != peer) {
            self.notify(user, previous.peer);
        }
        self.notify(user, peer);
    }

    fn remove(&mut self, user: i32, remove: impl Fn(&Endpoint) -> bool) {
        let Some(all) = self.online.get_mut(&user) else {
            return;
        };
        let mut affected = Vec::new();
        all.retain(|source| {
            if !remove(source) {
                return true;
            }
            // A late disconnect must not reveal which conversation expired long ago.
            if let Some(action) = source.current.filter(|a| a.until > Instant::now()) {
                affected.push(action.peer);
            }
            false
        });
        if all.is_empty() {
            self.online.remove(&user);
        }
        for peer in affected {
            self.notify(user, peer);
        }
    }

    fn resolve(&self, user: i32, actor: i32, now: Instant) -> Event {
        let latest = self
            .online
            .get(&actor)
            .into_iter()
            .flatten()
            .filter_map(|source| source.current)
            .filter(|activity| activity.peer == user && activity.until > now)
            .max_by_key(|a| a.until);
        match latest {
            Some(activity) => event(
                actor,
                activity.action,
                (activity.until - now).as_millis().max(1) as u32,
            ),
            None => event(actor, ChatAction::Idle, 0),
        }
    }
}

impl ChatActions {
    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn subscribe(
        &self,
        identity: &Identity,
        expires_ms: i64,
        bot_changes: &ChangeEvents,
    ) -> Watch {
        let queue = Arc::new(Queue::default());
        let user = identity.key.user_id;
        self.registry()
            .online
            .entry(user)
            .or_default()
            .push(Endpoint {
                identity: identity.clone(),
                queue: queue.clone(),
                current: None,
            });
        Watch {
            actions: self.clone(),
            queue,
            user,
            expires_ms,
            refill: Instant::now(),
            thinking: Thinking::subscribe(bot_changes, user),
        }
    }

    pub(super) fn credentials_changed(&self, identity: &Identity, signed_out: bool) {
        self.registry().remove(identity.key.user_id, |source| {
            identity.key == source.identity.key
                && (identity.session_id == source.identity.session_id) == signed_out
        });
    }
}

impl Watch {
    pub(super) fn refresh(&mut self, expires_ms: i64) {
        self.expires_ms = expires_ms;
    }

    fn admit(&mut self, now: Instant) -> Result<(), ErrorCode> {
        let next = self.refill.max(now) + REFILL;
        if next > now + REFILL * BURST {
            return Err(ErrorCode::RateLimited);
        }
        self.refill = next;
        Ok(())
    }

    pub(super) fn set(
        &mut self,
        pool: &Pool,
        input: rl::SetChatActionRequest,
    ) -> Result<rl::Response, ErrorCode> {
        let action = ChatAction::try_from(input.action).map_err(|_| ErrorCode::InvalidArgument)?;
        let peer = input.peer_id;
        let pair = PrivateChat::new([self.user, peer]).map_err(|_| ErrorCode::InvalidArgument)?;
        if peer == bot::ID || action == ChatAction::Thinking {
            return Err(ErrorCode::InvalidArgument);
        }
        let now = Instant::now();
        // Stopping an actual action must work even when the start budget is exhausted.
        if let Err(code) = self.admit(now) {
            if action != ChatAction::Idle || !self.is_active(peer) {
                return Err(code);
            }
        }
        MysqlMessages::friends(pool.clone(), pair).authorize(&mut connection(pool)?)?;
        let remaining = self.expires_ms.saturating_sub(unix_millis());
        if remaining <= 0 {
            return Err(ErrorCode::Unauthenticated);
        }
        let activity = (action != ChatAction::Idle).then_some(Activity {
            peer,
            action,
            until: now + HUMAN_TTL.min(Duration::from_millis(remaining as u64)),
        });
        self.actions
            .registry()
            .update(self.user, &self.queue, peer, activity);
        Ok(rl::Response::SetChatAction(rl::SetChatActionResponse {}))
    }

    pub(super) fn clear(&self, peer: i32) {
        self.actions
            .registry()
            .update(self.user, &self.queue, peer, None);
    }

    fn is_active(&self, peer: i32) -> bool {
        self.actions
            .registry()
            .online
            .get(&self.user)
            .is_some_and(|all| {
                all.iter().any(|source| {
                    Arc::ptr_eq(&source.queue, &self.queue)
                        && source.current.is_some_and(|activity| {
                            activity.peer == peer && activity.until > Instant::now()
                        })
                })
            })
    }

    pub(super) async fn next(&self, pool: &Pool) -> std::io::Result<Event> {
        tokio::select! {
            actor = self.queue.next() => Ok(self.actions.registry().resolve(self.user, actor, Instant::now())),
            answer = self.thinking.next(pool, self.user) => answer,
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.actions
            .registry()
            .remove(self.user, |source| Arc::ptr_eq(&source.queue, &self.queue));
    }
}
