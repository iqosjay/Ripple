//! Shared framing for the Rust server and the Windows client.

pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/ripple.v1.rs"));
}

pub mod demo;
mod envelope;
pub mod tls;

use std::io;

use prost::Message;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u32 = 1;
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// A clean EOF is allowed only at a frame boundary. Drop the stream after any
/// read error or cancellation, since part of the next frame may be consumed.
pub async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> io::Result<Option<pb::Frame>> {
    let mut length = [0_u8; 4];
    if stream.read(&mut length[..1]).await? == 0 {
        return Ok(None);
    }
    stream.read_exact(&mut length[1..]).await?;
    let size = u32::from_be_bytes(length) as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid frame length",
        ));
    }
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await?;
    let frame = pb::Frame::decode(body.as_slice())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "malformed protobuf frame"))?;
    envelope::validate(&frame)?;
    Ok(Some(frame))
}

/// Only one writer may own the stream. Flush the prefix and body as a single unit.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    stream: &mut W,
    frame: &pb::Frame,
) -> io::Result<()> {
    envelope::validate(frame)?;
    let size = frame.encoded_len();
    if !(1..=MAX_FRAME_BYTES).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid outbound frame length",
        ));
    }
    let mut bytes = Vec::with_capacity(size + 4);
    bytes.extend_from_slice(&(size as u32).to_be_bytes());
    frame.encode(&mut bytes).map_err(io::Error::other)?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}
