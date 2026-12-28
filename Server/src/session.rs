mod durable;
mod protection;
mod token_manager;

pub(crate) use durable::DurableSessions;

use ripple_wire::rl::{self, ErrorCode};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct SessionKey {
    pub(crate) user_id: i32,
    pub(crate) platform: i32,
}

// A reconnect inherits the login ID, while a fresh login replaces it for just this platform.
#[derive(Clone)]
pub(crate) struct Identity {
    pub(crate) key: SessionKey,
    pub(crate) session_id: Vec<u8>,
}

pub(crate) struct Session {
    pub(crate) device: rl::Device,
    pub(crate) current: rl::Session,
    previous_refresh: Option<rl::RefreshSessionRequest>,
}

impl Session {
    pub(crate) fn new(device: rl::Device, account: rl::Account) -> Result<Self, ErrorCode> {
        let mut session = Self {
            device,
            current: rl::Session {
                session_id: Uuid::new_v4().as_bytes().to_vec(),
                account: Some(account),
                ..Default::default()
            },
            previous_refresh: None,
        };
        session.rotate()?;
        Ok(session)
    }
}
