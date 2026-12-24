use super::event;
use crate::{
    repository::message_repository::MessageRepository,
    service::conversation_service::PrivateChat,
    session::{Identity, SessionManager},
};
use ripple_wire::pb;
use std::{future::pending, io, sync::RwLock};
use tokio::sync::watch;

pub(crate) struct Subscription {
    latest: watch::Receiver<usize>,
    cursor: usize,
}

pub(crate) fn publish(sessions: &SessionManager, chat: &PrivateChat, latest: usize) {
    sessions.notify(&chat.members, latest);
}

impl Subscription {
    pub(crate) fn new(sessions: &mut SessionManager, identity: &Identity, cursor: usize) -> Self {
        Self {
            latest: sessions.subscribe(identity, cursor),
            cursor,
        }
    }

    pub(crate) async fn next(
        &mut self,
        identity: &Identity,
        sessions: &RwLock<SessionManager>,
        messages: &RwLock<MessageRepository>,
        chat: &PrivateChat,
    ) -> io::Result<pb::SyncEvent> {
        let cursor = self.cursor;
        // A revoked route stops delivery. Keep the socket available for SESSION_REPLACED.
        let ready = self.latest.wait_for(|&count| count > cursor).await.is_ok();
        if !ready {
            return pending().await;
        }

        // Notifications convey no authority. Never retain either guard over a suspension.
        let next = {
            let sessions = sessions
                .read()
                .map_err(|_| io::Error::other("Session lock failed"))?;
            if let Ok(viewer) = sessions.authorize(identity) {
                let messages = messages
                    .read()
                    .map_err(|_| io::Error::other("Message lock failed"))?;
                Some(
                    event(&messages, chat, viewer, cursor)
                        .map_err(|_| io::Error::other("Invalid push cursor"))?,
                )
            } else {
                None
            }
        };
        let Some(next) = next else {
            return pending().await;
        };
        self.cursor += 1;
        Ok(next)
    }
}
