//! Wake only opted-in connections of the affected accounts. A notice never carries content.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::Notify;

type Listeners = Arc<Mutex<HashMap<i32, Vec<Weak<Notify>>>>>;

#[derive(Default)]
pub(super) struct GroupEvents(Listeners);

pub(super) struct GroupWatch {
    user: i32,
    notice: Arc<Notify>,
    listeners: Listeners,
}

impl GroupEvents {
    pub(super) fn subscribe(&self, user: i32) -> GroupWatch {
        let notice = Arc::new(Notify::new());
        self.0
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .entry(user)
            .or_default()
            .push(Arc::downgrade(&notice));
        GroupWatch {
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

impl GroupWatch {
    pub(super) fn notifier(&self) -> Arc<Notify> {
        self.notice.clone()
    }
    pub(super) async fn wait(&self) {
        self.notice.notified().await;
    }
}

impl Drop for GroupWatch {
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
