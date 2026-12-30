//! Shared async connection and blocking facade for native worker threads.
pub use ripple_wire::{message_text, rl};
use rl::{request::Payload as Input, response::Payload as Output};
use tokio::runtime::{Builder, Runtime};

mod activity;
pub use activity::ChatActionUpdate;
mod audio;
pub use audio::mic_level;
mod auth;
mod calls;
mod chat;
pub use chat::GroupOptions;
mod media;
pub use chat::nickname as valid_nickname;
pub use media::{ChatUpload, Download};
mod async_client;
mod private;
pub use private::history::{HistoryTicket, SecurityCenter, SecurityDevice};
pub use private::{MessageIssue, MessageIssues};
mod transport;
mod validation;
pub use async_client::AsyncClient;
pub use transport::{ProfileChanges, Signal};
pub use validation::{valid_chat_message, valid_read_receipts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Status {
    Invalid = 1,
    Io,
    Timeout,
    Tls,
    Protocol,
    InvalidCode,
    RateLimited,
    Rejected,
    Unsupported,
    Unavailable,
    NotFound,
    PermissionDenied,
    CallBusy,
    PeerOffline,
}

type Result<T> = std::result::Result<T, Status>;

fn ensure(condition: bool) -> Result<()> {
    condition.then_some(()).ok_or(Status::Invalid)
}

pub fn operation() -> Vec<u8> {
    uuid::Uuid::new_v4().into_bytes().to_vec()
}

pub fn valid_uuid(id: &[u8]) -> bool {
    id.len() == 16 && id[6] & 0xf0 == 0x40 && id[8] & 0xc0 == 0x80
}

pub use ripple_wire::profile::{
    lookup, normalized_email, valid_bio, valid_email, valid_gender, valid_password,
};

pub fn conversation(viewer: i32, peer: i32) -> i64 {
    if viewer <= 0 || peer <= 0 || viewer == peer {
        return 0;
    }
    (i64::from(viewer.max(peer)) << 32) | i64::from(viewer.min(peer))
}

/// Positive keys identify private peers. A negative key names a group in the local UI.
pub fn room_conversation(viewer: i32, room: i32) -> i64 {
    if viewer > 0 && room < 0 {
        room.checked_neg().map(i64::from).unwrap_or_default()
    } else {
        conversation(viewer, room)
    }
}

/// Group rooms occupy the low word only. Account 1 is the server-side bot.
pub fn is_private_chat(id: i64) -> bool {
    id >> 32 > 0 && (id as i32) > 1
}

/// Synchronous facade for Android and desktop workers.
pub struct Client {
    inner: AsyncClient,
    runtime: Runtime,
}

fn classify(error: &rl::Error) -> Status {
    use rl::ErrorCode::*;
    match error.code() {
        AlreadyDecided | Conflict | CursorExpired | InvalidArgument | IdempotencyMismatch
        | ChunkOffset | DigestMismatch | FileTooLarge => Status::Invalid,
        InvalidCode => Status::InvalidCode,
        RateLimited => Status::RateLimited,
        Unauthenticated | SessionReplaced if !error.retryable => Status::Rejected,
        NotFound | GroupDissolved if !error.retryable => Status::NotFound,
        PermissionDenied | NotMember | NotContact if !error.retryable => Status::PermissionDenied,
        CallBusy => Status::CallBusy,
        PeerOffline => Status::PeerOffline,
        UnsupportedMethod => Status::Unsupported,
        Protocol | UnsupportedVersion => Status::Protocol,
        _ => Status::Unavailable,
    }
}

impl Client {
    pub fn open(
        ip: &str,
        port: u16,
        ca: &[u8],
        device: &[u8],
        platform: rl::Platform,
    ) -> Result<Self> {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Status::Io)?;
        let inner = runtime.block_on(AsyncClient::open(ip, port, ca, device, platform))?;
        Ok(Self { inner, runtime })
    }

    pub fn call(&mut self, input: Input) -> Result<Output> {
        self.runtime.block_on(self.inner.call(input))
    }

    pub fn retry_after_ms(&self) -> u32 {
        self.inner.retry_after_ms()
    }
    pub fn signal(&self) -> Signal {
        self.inner.signal()
    }
    pub fn supports_profiles(&self) -> bool {
        self.inner.supports_profiles()
    }
    pub fn supports_message_events(&self) -> bool {
        self.inner.supports_message_events()
    }
    pub fn supports_group_profiles(&self) -> bool {
        self.inner.supports_group_profiles()
    }
    pub fn take_inbox_change(&mut self) -> bool {
        self.inner.take_inbox_change()
    }
    pub fn take_profile_changes(&mut self) -> ProfileChanges {
        self.inner.take_profile_changes()
    }

    pub fn take_group_change(&mut self) -> bool {
        self.inner.take_group_change()
    }

    pub fn poll(&mut self, after: i64) -> Result<()> {
        ensure(self.user_id() > 0 && after >= 0)?;
        match self.call(Input::GetUpdates(rl::GetUpdatesRequest {
            after_seq: after,
            limit: 64,
        }))? {
            Output::GetUpdates(updates) if updates.events.is_empty() => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn await_updates(&mut self, after: i64, timeout_ms: i32) -> Result<()> {
        ensure(self.user_id() > 0 && after >= 0 && timeout_ms >= 0)?;
        if self
            .runtime
            .block_on(self.inner.link.wait(timeout_ms as u64))?
        {
            self.poll(after)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_credential_rejections_end_authentication() {
        for code in [
            rl::ErrorCode::Unauthenticated,
            rl::ErrorCode::SessionReplaced,
        ] {
            let mut e = rl::Error {
                code: code as i32,
                ..Default::default()
            };
            assert_eq!(classify(&e), Status::Rejected);
            e.retryable = true;
            assert_eq!(classify(&e), Status::Unavailable);
        }
        for code in [rl::ErrorCode::PermissionDenied as i32, 50001] {
            assert_ne!(
                classify(&rl::Error {
                    code,
                    ..Default::default()
                }),
                Status::Rejected
            );
        }
    }

    #[test]
    fn stable_private_ids_and_identity_limits() {
        assert_eq!(conversation(10000, 1), (10000i64 << 32) + 1);
        assert_eq!(conversation(1, 10000), conversation(10000, 1));
        assert_eq!(conversation(10000, 10000), 0);
        assert_eq!(room_conversation(10000, 42), conversation(10000, 42));
        assert_eq!(room_conversation(10000, -42), 42);
        assert_eq!(room_conversation(10000, i32::MIN), 0);
        assert_eq!(room_conversation(10000, 0), 0);
        assert_eq!(room_conversation(0, -42), 0);
        assert!(valid_uuid(&operation()));
        assert!(!valid_uuid(&[0; 16]));
        assert!(valid_email("a+mobile@example.test"));
        assert!(!valid_email("a@example..test"));
        assert!(chat::nickname(&"🌊".repeat(32)));
        assert!(!chat::nickname(&"🌊".repeat(33)));
        assert!(!chat::nickname(" A"));
        assert!(!chat::valid_description("abc\u{202e}"));
    }
}
