//! Async transport of complete frames over any ordered byte stream.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{codec, pb};

/// A clean EOF is allowed only at a frame boundary. Drop the stream after any
/// read error or cancellation, since part of the next frame may be consumed.
pub async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> io::Result<Option<pb::Frame>> {
    let mut prefix = [0_u8; codec::PREFIX_BYTES];
    if stream.read(&mut prefix[..1]).await? == 0 {
        return Ok(None);
    }
    stream.read_exact(&mut prefix[1..]).await?;
    let size = codec::decode_length(prefix)?;
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await?;
    codec::decode_body(&body).map(Some)
}

/// Only one writer may own the stream. Flush the prefix and body as a single unit.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    stream: &mut W,
    frame: &pb::Frame,
) -> io::Result<()> {
    let bytes = codec::encode(frame)?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}
