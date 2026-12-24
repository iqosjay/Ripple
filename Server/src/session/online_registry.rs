use std::collections::HashMap;

use tokio::sync::watch;

use super::SessionKey;

// Each slot exists at most as long as its login. Only live receivers count as online.
#[derive(Default)]
pub(super) struct OnlineRegistry {
    routes: HashMap<SessionKey, watch::Sender<usize>>,
}

impl OnlineRegistry {
    pub(super) fn subscribe(&mut self, key: SessionKey, cursor: usize) -> watch::Receiver<usize> {
        self.routes
            .entry(key)
            .or_insert_with(|| watch::channel(cursor).0)
            .subscribe()
    }

    pub(super) fn revoke(&mut self, key: SessionKey) {
        self.routes.remove(&key);
    }

    pub(super) fn notify(&self, recipients: &[i32], latest: usize) {
        for (key, sender) in &self.routes {
            if recipients.contains(&key.user_id) && sender.receiver_count() != 0 {
                // Commits are ordered, but their workers can finish out of order.
                sender.send_if_modified(|cursor| {
                    if latest <= *cursor {
                        return false;
                    }
                    *cursor = latest;
                    true
                });
            }
        }
    }
}
