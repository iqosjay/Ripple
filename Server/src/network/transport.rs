use std::{fs, io, path::Path, sync::Arc, time::Duration};

use crate::gateway::RequestContext;
use ripple_wire::{
    read_frame_at,
    rl::{self, Frame},
    tls::server_config,
    write_frame_at,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf},
    net::TcpStream,
    time::{timeout, timeout_at, Instant},
};
use tokio_rustls::{server::TlsStream, TlsAcceptor};

const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn tls_acceptor(cert: &Path, key: &Path) -> io::Result<TlsAcceptor> {
    let config = server_config(&fs::read(cert)?, &fs::read(key)?)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

pub(super) async fn accept(
    socket: TcpStream,
    acceptor: TlsAcceptor,
    deadline: Instant,
) -> io::Result<TlsStream<TcpStream>> {
    socket.set_nodelay(true)?;
    timeout_at(deadline, acceptor.accept(socket))
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
}

pub(super) trait FrameReader {
    async fn read_rl(&mut self, layer: u32) -> io::Result<Option<Frame>>;
}

pub(super) trait FrameWriter {
    async fn write_rl(&mut self, frame: &Frame, layer: u32) -> io::Result<()>;
}

impl<S: AsyncRead + AsyncWrite + Unpin> FrameReader for ReadHalf<S> {
    async fn read_rl(&mut self, layer: u32) -> io::Result<Option<Frame>> {
        read_frame_at(self, layer).await
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> FrameWriter for WriteHalf<S> {
    async fn write_rl(&mut self, frame: &Frame, layer: u32) -> io::Result<()> {
        write_frame_at(self, frame, layer).await
    }
}

pub(super) async fn send(
    writer: &mut impl FrameWriter,
    frame: &mut Frame,
    context: &RequestContext,
) -> io::Result<()> {
    let layer = context.layer();
    super::receipts::project(frame, layer)?;
    let permit = context.write_permit(&frame.packet)?;
    timeout(WRITE_TIMEOUT, async {
        let Some(permit) = permit else {
            return writer.write_rl(frame, layer).await;
        };
        if let Err(code) = permit.verify().await? {
            if matches!(frame.packet, rl::FramePacket::Event(_)) {
                return Ok(());
            }
            if matches!(
                code,
                rl::ErrorCode::SessionReplaced | rl::ErrorCode::Unauthenticated
            ) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            frame.packet = rl::FramePacket::Response(rl::Response::Error(rl::Error {
                code: code as i32,
                ..Default::default()
            }));
            return writer.write_rl(frame, layer).await;
        }
        // Only stalled writes need repeated checks. Never append a fault to a partial frame.
        tokio::select! {
            result = writer.write_rl(frame, layer) => result,
            revoked = async {
                loop {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    if permit.verify().await?.is_err() {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                }
            } => revoked,
        }
    })
    .await
    .map_err(|_| io::ErrorKind::TimedOut)?
}

pub(super) async fn close(stream: &mut (impl AsyncWrite + Unpin)) {
    let _ = timeout(CLOSE_TIMEOUT, stream.shutdown()).await;
}
