//! Per-connection state is private to Client. Services shares no sockets or request IDs.

mod auth_service;
mod change_events;
mod client;
mod contact_service;
pub(crate) mod conversation_service;
mod direct_service;
pub(crate) mod email_auth;
mod file_service;
mod group_service;
mod mailer;
mod message_service;
mod password;
mod profile_service;
mod rate_limiter;
mod receipt_service;
mod sync_service;
#[cfg(test)]
mod tests;

use crate::repository::group_repository::Groups;
use crate::{
    push::Subscription,
    repository::{
        database, message_repository::MessageRepository, profile_repository::Profiles,
        user_repository::UserRepository,
    },
    session::{DurableSessions, Identity, SessionManager},
};
use auth_service::{AuthService, Challenge, DeliverCode, GenerateCode};
use conversation_service::PrivateChat;
use file_service::FileService;
use ripple_wire::pb;
use std::{
    io,
    path::PathBuf,
    sync::{Arc, RwLock},
};

#[derive(Clone)]
pub(crate) struct Services(Arc<Backend>);

struct Backend {
    auth: AuthService,
    chat: PrivateChat,
    max_text_bytes: usize,
    // Lock session access before storage. Persistent requests run on bounded blocking workers.
    sessions: RwLock<SessionManager>,
    messages: MessageRepository,
    groups: Groups,
    group_events: change_events::ChangeEvents,
    files: FileService,
    profiles: RwLock<Profiles>,
}

impl Services {
    pub(crate) fn with_mysql(mut self, directory: PathBuf) -> io::Result<Self> {
        let backend = Arc::get_mut(&mut self.0).ok_or_else(|| {
            io::Error::other("Storage must be configured before accepting clients")
        })?;
        let pool = database::open()?;
        if std::env::var_os("RIPPLE_AUTH_KEY_FILE").is_some() {
            let store = DurableSessions::open(pool.clone(), true)?;
            backend.sessions = RwLock::new(SessionManager::persistent(store));
        }
        backend.messages = MessageRepository::mysql(pool.clone(), backend.chat)?;
        backend.groups = Groups::mysql(pool.clone(), false);
        backend.profiles = RwLock::new(Profiles::open(pool.clone())?);
        backend.files = FileService::mysql(pool, directory)?;
        Ok(self)
    }

    pub(crate) fn persistent(&self) -> bool {
        self.0.messages.persistent()
    }

    pub(crate) fn private_chat(
        accounts: [pb::Account; 2],
        max_text_bytes: usize,
        generate: GenerateCode,
        deliver: DeliverCode,
    ) -> io::Result<Self> {
        let (users, ids) = UserRepository::new(accounts)?;
        let chat = PrivateChat::new(ids)?;
        Ok(Self(Arc::new(Backend {
            auth: AuthService {
                users,
                limiter: Default::default(),
                generate,
                deliver,
            },
            chat,
            max_text_bytes,
            sessions: RwLock::default(),
            messages: MessageRepository::memory(chat),
            groups: Groups::default(),
            group_events: Default::default(),
            files: FileService::default(),
            profiles: RwLock::default(),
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
    group_watch: Option<change_events::ChangeWatch>,
}
