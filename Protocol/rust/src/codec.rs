//! Ripple v1 uses a fixed-width length prefix outside the RL record.

use std::io;

use rl_runtime::Wire;

use crate::{envelope, rl::Frame};

pub const PREFIX_BYTES: usize = 4;
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Reject untrusted lengths before the stream reader reserves a body buffer.
pub fn decode_length(prefix: [u8; PREFIX_BYTES]) -> io::Result<usize> {
    let size = u32::from_be_bytes(prefix) as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid frame length",
        ));
    }
    Ok(size)
}

pub fn decode_body(body: &[u8]) -> io::Result<Frame> {
    decode_body_at(body, crate::LAYER)
}

pub fn decode_body_at(body: &[u8], layer: u32) -> io::Result<Frame> {
    if !(1..=crate::LAYER).contains(&layer) {
        return Err(rl_runtime::invalid("unsupported layer"));
    }
    if body.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversize RL frame",
        ));
    }
    let frame = Frame::decode_layer(body, layer)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "malformed RL frame"))?;
    envelope::validate(&frame)?;
    Ok(frame)
}

pub fn encode(frame: &Frame) -> io::Result<Vec<u8>> {
    encode_at(frame, crate::LAYER)
}

pub fn encode_at(frame: &Frame, layer: u32) -> io::Result<Vec<u8>> {
    if !(1..=crate::LAYER).contains(&layer) {
        return Err(rl_runtime::invalid("unsupported layer"));
    }
    envelope::validate(frame)?;
    let mut bytes = frame.encode_layer(MAX_FRAME_BYTES, &[0; PREFIX_BYTES], layer)?;
    let size = (bytes.len() - PREFIX_BYTES) as u32;
    bytes[..PREFIX_BYTES].copy_from_slice(&size.to_be_bytes());
    Ok(bytes)
}

#[cfg(test)]
mod tests;
