//! Per-connection state is private to Client. Services shares no sockets or request IDs.

mod auth_service;
mod client;
pub(crate) mod conversation_service;
mod file_service;
mod message_service;
mod rate_limiter;
mod sync_service;
#[cfg(test)]
mod tests;

use crate::{
    push::Subscription,
    repository::{message_repository::MessageRepository, user_repository::UserRepository},
    session::{Identity, SessionManager},
};
use auth_service::{AuthService, Challenge, DeliverCode};
use conversation_service::PrivateChat;
use file_service::FileService;
use ripple_wire::pb;
use std::{
    io,
    sync::{Arc, RwLock},
};

#[derive(Clone)]
pub(crate) struct Services(Arc<Backend>);

struct Backend {
    auth: AuthService,
    chat: PrivateChat,
    max_text_bytes: usize,
    // Take session access before message or file locks. No network I/O under these locks.
    sessions: RwLock<SessionManager>,
    messages: RwLock<MessageRepository>,
    files: FileService,
}

impl Services {
    pub(crate) fn private_chat(
        accounts: [pb::Account; 2],
        max_text_bytes: usize,
        deliver: DeliverCode,
    ) -> io::Result<Self> {
        let (users, ids) = UserRepository::new(accounts)?;
        Ok(Self(Arc::new(Backend {
            auth: AuthService {
                users,
                limiter: Default::default(),
                deliver,
            },
            chat: PrivateChat::new(ids)?,
            max_text_bytes,
            sessions: RwLock::default(),
            messages: RwLock::default(),
            files: FileService::default(),
        })))
    }
}

pub(crate) struct Client {
    services: Services,
    device: pb::Device,
    challenge: Option<Challenge>,
    identity: Option<Identity>,
    push_enabled: bool,
    subscription: Option<Subscription>,
}
