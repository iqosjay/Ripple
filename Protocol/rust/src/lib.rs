//! Shared framing for the Rust server and the Windows client.

pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/ripple.v1.rs"));
}

mod codec;
pub mod demo;
mod envelope;
mod frame;
pub mod message_text;
pub mod tls;

pub use codec::MAX_FRAME_BYTES;
pub use frame::{read_frame, write_frame};

pub const VERSION: u32 = 1;
