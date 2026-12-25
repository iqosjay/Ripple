//! Wake only opted-in connections of the affected accounts. A notice never carries content.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::Notify;

type Listeners = Arc<Mutex<HashMap<i32, Vec<Weak<Notify>>>>>;

#[derive(Default)]
pub(super) struct ChangeEvents(Listeners);

pub(super) struct ChangeWatch {
    user: i32,
    notice: Arc<Notify>,
    listeners: Listeners,
}

// The next request can cancel an event while its session is being authorized.
// Keep the wakeup until the connection has actually accepted the event.
pub(super) struct PendingChange<'a>(Option<&'a Notify>);

impl PendingChange<'_> {
    pub(super) fn consume(mut self) {
        self.0 = None;
    }
}

impl Drop for PendingChange<'_> {
    fn drop(&mut self) {
        if let Some(notice) = self.0 {
            notice.notify_one();
        }
    }
}

impl ChangeEvents {
    pub(super) fn subscribe(&self, user: i32) -> ChangeWatch {
        let notice = Arc::new(Notify::new());
        self.0
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .entry(user)
            .or_default()
            .push(Arc::downgrade(&notice));
        ChangeWatch {
            user,
            notice,
            listeners: self.0.clone(),
        }
    }

    // Called after commit. Multiple writes can share a single pending notification.
    pub(super) fn publish(&self, recipients: &[i32]) {
        let listeners = self.0.lock().unwrap_or_else(|x| x.into_inner());
        for uid in recipients {
            for target in listeners
                .get(uid)
                .into_iter()
                .flatten()
                .filter_map(Weak::upgrade)
            {
                target.notify_one();
            }
        }
    }
}

impl ChangeWatch {
    pub(super) fn notifier(&self) -> Arc<Notify> {
        self.notice.clone()
    }
    pub(super) async fn wait(&self) -> PendingChange<'_> {
        self.notice.notified().await;
        PendingChange(Some(&self.notice))
    }
}

impl Drop for ChangeWatch {
    fn drop(&mut self) {
        let mut listeners = self.listeners.lock().unwrap_or_else(|x| x.into_inner());
        if let Some(entries) = listeners.get_mut(&self.user) {
            let key = Arc::downgrade(&self.notice);
            entries.retain(|target| !target.ptr_eq(&key));
            if entries.is_empty() {
                listeners.remove(&self.user);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    #[tokio::test]
    async fn cancellation_preserves_the_notice_until_delivery() {
        let events = ChangeEvents::default();
        let watch = events.subscribe(5);
        let other = events.subscribe(6);
        events.publish(&[5]);
        drop(watch.wait().await);
        timeout(Duration::from_secs(1), watch.wait())
            .await
            .unwrap()
            .consume();
        assert!(timeout(Duration::from_millis(10), watch.wait())
            .await
            .is_err());
        assert!(timeout(Duration::from_millis(10), other.wait())
            .await
            .is_err());
    }
}
