//! One bounded, cancellable hint queue per live session connection.
use super::change_events::ChangeEvents;
use crate::{
    repository::{
        database,
        profile_notifications::{self, Notice, Target},
    },
    session::Identity,
};
use ripple_wire::rl::{Event, ProfileAccessChanged};
use std::{
    collections::{HashMap, VecDeque},
    io,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::sync::Notify;

const MAX_PENDING: usize = 256;
type Listeners = Arc<Mutex<HashMap<Vec<u8>, Vec<Weak<Queue>>>>>;

#[derive(Default)]
pub(super) struct ProfileEvents {
    listeners: Listeners,
    published: Notify,
}

pub(super) struct Watch {
    session_id: Vec<u8>,
    listeners: Listeners,
    queue: Arc<Queue>,
}

#[derive(Default)]
struct Queue {
    pending: Mutex<VecDeque<Notice>>,
    ready: Notify,
    revoked: Notify,
}

impl Queue {
    fn push(&self, notice: Notice) {
        let mut pending = self.pending.lock().unwrap_or_else(|x| x.into_inner());
        match notice {
            Notice::Access if pending.contains(&Notice::Access) => return,
            Notice::Revision(update) => {
                for item in &mut *pending {
                    if let Notice::Revision(saved) = item {
                        if saved.user_id == update.user_id {
                            saved.revision = saved.revision.max(update.revision);
                            return;
                        }
                    }
                }
            }
            _ => {}
        }
        if pending.len() >= MAX_PENDING {
            // A full rescan also recovers changes lost to a slow connection.
            pending.clear();
            pending.push_back(Notice::Access);
        } else {
            pending.push_back(notice);
        }
        self.ready.notify_one();
    }

    async fn pop(&self) -> Event {
        loop {
            if let Some(notice) = self
                .pending
                .lock()
                .unwrap_or_else(|x| x.into_inner())
                .pop_front()
            {
                return match notice {
                    Notice::Access => Event::ProfileAccessChanged(ProfileAccessChanged {}),
                    Notice::Revision(update) => Event::ProfileChanged(update),
                };
            }
            self.ready.notified().await;
        }
    }
}

impl Watch {
    pub(super) async fn next(&self) -> Event {
        tokio::select! {
            biased;
            _ = self.queue.revoked.notified() => Event::Revoked(ripple_wire::rl::SessionRevoked {
                session_id: self.session_id.clone(),
                replaced: false,
            }),
            notice = self.queue.pop() => notice,
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let mut listeners = self.listeners.lock().unwrap_or_else(|x| x.into_inner());
        if let Some(entries) = listeners.get_mut(&self.session_id) {
            let key = Arc::downgrade(&self.queue);
            entries.retain(|entry| !entry.ptr_eq(&key));
            if entries.is_empty() {
                listeners.remove(&self.session_id);
            }
        }
    }
}

impl ProfileEvents {
    pub(super) fn subscribe(&self, identity: &Identity) -> Watch {
        let queue = Arc::new(Queue::default());
        let session_id = identity.session_id.clone();
        self.listeners
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .entry(session_id.clone())
            .or_default()
            .push(Arc::downgrade(&queue));
        Watch {
            session_id,
            listeners: self.listeners.clone(),
            queue,
        }
    }

    pub(super) fn wake(&self) {
        self.published.notify_one();
    }

    // Session-specific queues also cover idle clients with no active conversation.
    pub(super) fn revoke(&self, identity: &Identity) {
        let listeners = self.listeners.lock().unwrap_or_else(|x| x.into_inner());
        for queue in listeners
            .get(&identity.session_id)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
        {
            queue.revoked.notify_one();
        }
    }

    fn publish(&self, session_id: &[u8], notice: Notice) {
        let listeners = self.listeners.lock().unwrap_or_else(|x| x.into_inner());
        for queue in listeners
            .get(session_id)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
        {
            queue.push(notice);
        }
    }

    fn deliver(
        &self,
        notice: Notice,
        targets: Vec<Target>,
        inbox: &ChangeEvents,
        groups: &ChangeEvents,
    ) {
        for target in targets {
            self.publish(&target.session_id, notice);
            if target.inbox {
                inbox.publish(&[target.viewer]);
            }
            if target.groups {
                groups.publish(&[target.viewer]);
            }
        }
    }

    // Run alongside the listener. Startup drains orphaned commits, and an occasional
    // poll repairs a missed wakeup if the request worker failed just after commit.
    pub(super) async fn run(&self, service: Arc<super::email_auth::EmailAuth>) {
        let mut backoff = Duration::from_secs(1);
        loop {
            let worker = service.clone();
            let drained = database::run(move || {
                profile_notifications::drain(&worker.sessions().pool, |notice, targets| {
                    worker.profile_events.deliver(
                        notice,
                        targets,
                        &worker.inbox_events,
                        &worker.group_events,
                    )
                })
                .map_err(|_| io::Error::other("Profile notification storage unavailable"))
            })
            .await;
            match drained {
                Ok(more) => {
                    backoff = Duration::from_secs(1);
                    if !more {
                        let _ =
                            tokio::time::timeout(Duration::from_secs(5), self.published.notified())
                                .await;
                    }
                }
                Err(_) => {
                    eprintln!("Profile notification delivery deferred");
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(Duration::from_secs(30));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionKey;
    use ripple_wire::rl::ProfileChanged;

    fn update(user_id: i32, revision: i64) -> Notice {
        Notice::Revision(ProfileChanged { user_id, revision })
    }

    #[tokio::test]
    async fn only_the_bound_session_receives_updates_and_unbind_drops_the_queue() {
        let events = ProfileEvents::default();
        let mut identity = Identity {
            key: SessionKey {
                user_id: 10000,
                platform: 1,
            },
            session_id: vec![1; 16],
        };
        let old = events.subscribe(&identity);
        identity.session_id = vec![2; 16];
        let current = events.subscribe(&identity);
        events.publish(&identity.session_id, update(12, 7));
        events.publish(&identity.session_id, update(12, 8));
        events.publish(&identity.session_id, update(12, 6));
        assert_eq!(
            current.next().await,
            Event::ProfileChanged(ProfileChanged {
                user_id: 12,
                revision: 8
            })
        );
        assert!(old.queue.pending.lock().unwrap().is_empty());
        assert!(current.queue.pending.lock().unwrap().is_empty());
        drop((old, current));
        assert!(events.listeners.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn overflow_becomes_an_anonymous_rescan_and_access_hints_coalesce() {
        let queue = Queue::default();
        for id in 1..=MAX_PENDING + 1 {
            queue.push(update(id as i32, 1));
        }
        queue.push(Notice::Access);
        assert_eq!(
            queue.pop().await,
            Event::ProfileAccessChanged(ProfileAccessChanged {})
        );
        assert!(queue.pending.lock().unwrap().is_empty());
    }
}
