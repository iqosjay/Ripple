mod durable;
mod online_registry;
mod protection;
mod session_manager;
mod token_manager;

pub(crate) use durable::DurableSessions;
pub(crate) use session_manager::SessionManager;

use ripple_wire::pb::{self, ErrorCode};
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
    pub(crate) device: pb::Device,
    pub(crate) current: pb::Session,
    previous_refresh: Option<pb::RefreshSessionRequest>,
}

impl Session {
    pub(crate) fn new(device: pb::Device, account: pb::Account) -> Result<Self, ErrorCode> {
        let mut session = Self {
            device,
            current: pb::Session {
                session_id: Uuid::new_v4().as_bytes().to_vec(),
                account: Some(account),
                ..Default::default()
            },
            previous_refresh: None,
        };
        // Demo CLI sessions remain connection-only. Email accounts use durable tokens on both platforms.
        let email_account = session.identity()?.key.user_id >= 10_000;
        if session.device.platform() == pb::Platform::Android || email_account {
            session.rotate()?;
        }
        Ok(session)
    }
}
