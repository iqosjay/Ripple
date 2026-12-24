use crate::{
    repository::message_repository::Positions,
    service::conversation_service::PrivateChat,
    session::{Identity, SessionManager},
};
use std::future::pending;
use tokio::sync::watch;

pub(crate) struct Subscription {
    latest: watch::Receiver<usize>,
    cursor: usize,
}

pub(crate) fn publish(sessions: &SessionManager, chat: &PrivateChat, positions: Positions) {
    for (member, latest) in chat.members.into_iter().zip(positions) {
        sessions.notify(&[member], latest);
    }
}

impl Subscription {
    pub(crate) fn new(sessions: &mut SessionManager, identity: &Identity, cursor: usize) -> Self {
        Self {
            latest: sessions.subscribe(identity, cursor),
            cursor,
        }
    }

    pub(crate) async fn wait(&mut self) -> usize {
        let cursor = self.cursor;
        if self.latest.wait_for(|&count| count > cursor).await.is_err() {
            return pending().await;
        }
        cursor
    }

    pub(crate) fn advance(&mut self) {
        self.cursor += 1;
    }
}
