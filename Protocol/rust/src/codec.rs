//! Ripple v1 uses a fixed-width length prefix outside the protobuf body.

use std::io;

use prost::Message;

use crate::{envelope, pb::Frame};

pub(crate) const PREFIX_BYTES: usize = 4;
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Reject untrusted lengths before the stream reader reserves a body buffer.
pub(crate) fn decode_length(prefix: [u8; PREFIX_BYTES]) -> io::Result<usize> {
    let size = u32::from_be_bytes(prefix) as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid frame length",
        ));
    }
    Ok(size)
}

pub(crate) fn decode_body(body: &[u8]) -> io::Result<Frame> {
    let frame = Frame::decode(body)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "malformed protobuf frame"))?;
    envelope::validate(&frame)?;
    Ok(frame)
}

pub(crate) fn encode(frame: &Frame) -> io::Result<Vec<u8>> {
    envelope::validate(frame)?;
    let size = frame.encoded_len();
    if !(1..=MAX_FRAME_BYTES).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid outbound frame length",
        ));
    }
    let mut bytes = Vec::with_capacity(size + PREFIX_BYTES);
    bytes.extend_from_slice(&(size as u32).to_be_bytes());
    frame.encode(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
