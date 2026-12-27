//! Shared framing for the Rust server and the native clients.

pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/ripple.v1.rs"));
}

pub mod codec;
pub mod ice;
pub use envelope::request_method;
mod envelope;
mod frame;
pub mod message_text;
pub mod profile;
pub mod tls;

pub use codec::MAX_FRAME_BYTES;
pub use frame::{read_frame, write_frame};

pub const VERSION: u32 = 1;
