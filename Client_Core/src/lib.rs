//! Blocking client for a dedicated native worker. Only Signal crosses the worker boundary.
use pb::{request::Payload as Input, response::Payload as Output};
pub use ripple_wire::pb;
use tokio::runtime::{Builder, Runtime};
use zeroize::Zeroizing;

mod audio;
pub use audio::mic_level;
mod auth;
mod calls;
mod chat;
mod media;
pub use media::Download;
mod transport;
mod validation;
use transport::Link;
pub use transport::Signal;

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

pub use ripple_wire::profile::{lookup, valid_bio, valid_email};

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

pub struct Client {
    link: Link,
    runtime: Runtime,
    hello: pb::HelloResponse,
    id: i32,
    email: Zeroizing<String>,
    access: Zeroizing<Vec<u8>>,
    refresh: Zeroizing<Vec<u8>>,
    retry: u32,
    error: Option<pb::ErrorCode>,
}

fn classify(error: &pb::Error) -> Status {
    use pb::ErrorCode::*;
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
        platform: pb::Platform,
    ) -> Result<Self> {
        ensure(
            valid_uuid(device)
                && port > 0
                && !ca.is_empty()
                && ca.len() <= 65536
                && matches!(
                    platform,
                    pb::Platform::Android | pb::Platform::WindowsDesktop
                ),
        )?;
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Status::Io)?;
        let link = runtime.block_on(Link::connect(ip, port, ca))?;
        let mut client = Self {
            link,
            runtime,
            hello: Default::default(),
            id: 0,
            email: Default::default(),
            access: Default::default(),
            refresh: Default::default(),
            retry: 0,
            error: None,
        };
        let Output::Hello(hello) = client.call(Input::Hello(pb::HelloRequest {
            supported_versions: vec![ripple_wire::VERSION],
            device: Some(pb::Device {
                device_id: device.to_vec(),
                platform: platform as i32,
            }),
            client_version: env!("CARGO_PKG_VERSION").to_string(),
            supports_message_events: true,
        }))?
        else {
            return Err(Status::Protocol);
        };
        if hello.selected_version != ripple_wire::VERSION
            || hello.server_time <= 0
            || hello.heartbeat_interval_ms == 0
            || !(1..=ripple_wire::MAX_FRAME_BYTES).contains(&(hello.max_frame_bytes as usize))
        {
            return Err(Status::Protocol);
        }
        client.link.limit = hello.max_frame_bytes as usize;
        client.hello = hello;
        client.runtime.block_on(client.link.ping())?;
        Ok(client)
    }

    pub fn call(&mut self, input: Input) -> Result<Output> {
        self.retry = 0;
        self.error = None;
        let output = self.runtime.block_on(self.link.call(input))?;
        if let Output::Error(error) = output {
            self.retry = error.retry_after_ms;
            self.error = pb::ErrorCode::try_from(error.code).ok();
            return Err(classify(&error));
        }
        Ok(output)
    }

    pub fn retry_after_ms(&self) -> u32 {
        self.retry
    }
    pub fn signal(&self) -> Signal {
        self.link.signal.clone()
    }
    pub fn supports_profiles(&self) -> bool {
        self.hello.supports_profiles
    }
    pub fn supports_message_events(&self) -> bool {
        self.hello.supports_message_events
    }
    pub fn supports_group_profiles(&self) -> bool {
        self.hello.supports_group_profiles
    }
    pub fn take_inbox_change(&mut self) -> bool {
        std::mem::take(&mut self.link.inbox)
    }
    pub fn take_group_change(&mut self) -> bool {
        std::mem::take(&mut self.link.groups)
    }

    pub fn poll(&mut self, after: i64) -> Result<()> {
        ensure(self.id > 0 && after >= 0)?;
        match self.call(Input::GetUpdates(pb::GetUpdatesRequest {
            after_seq: after,
            limit: 64,
        }))? {
            Output::GetUpdates(updates) if updates.events.is_empty() => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn await_updates(&mut self, after: i64, timeout_ms: i32) -> Result<()> {
        ensure(self.id > 0 && after >= 0 && timeout_ms >= 0)?;
        if self.runtime.block_on(self.link.wait(timeout_ms as u64))? {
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
            pb::ErrorCode::Unauthenticated,
            pb::ErrorCode::SessionReplaced,
        ] {
            let mut e = pb::Error {
                code: code as i32,
                ..Default::default()
            };
            assert_eq!(classify(&e), Status::Rejected);
            e.retryable = true;
            assert_eq!(classify(&e), Status::Unavailable);
        }
        for code in [pb::ErrorCode::PermissionDenied as i32, 50001] {
            assert_ne!(
                classify(&pb::Error {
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
