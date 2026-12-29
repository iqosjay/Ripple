//! Shared framing for the Rust server and the native clients.

pub mod rl {
    include!(concat!(env!("OUT_DIR"), "/ripple.v1.rs"));
    pub mod request {
        pub use super::Request as Payload;
    }
    pub mod response {
        pub use super::Response as Payload;
    }
    pub mod event {
        pub use super::Event as Payload;
    }
}

pub mod codec;
pub mod ice;
pub use rl::request_method;
mod envelope;
mod frame;
pub mod message_text;
pub mod profile;
pub mod tls;

pub use codec::MAX_FRAME_BYTES;
pub use frame::{read_frame, read_frame_at, write_frame, write_frame_at};
pub use rl::LAYER;

impl rl::Platform {
    pub fn supports_hello(self) -> bool {
        matches!(
            self,
            Self::Android
                | Self::WindowsCli
                | Self::WindowsDesktop
                | Self::LinuxCli
                | Self::LinuxDesktop
        )
    }
}
