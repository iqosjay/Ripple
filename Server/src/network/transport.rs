use std::{fs, io, path::Path, sync::Arc, time::Duration};

use crate::gateway::RequestContext;
use ripple_wire::{
    read_frame_at,
    rl::{self, Frame},
    tls::server_config,
    write_frame_at,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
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

pub(super) async fn read(
    reader: &mut (impl AsyncRead + Unpin),
    deadline: Instant,
    layer: u32,
) -> io::Result<Option<Frame>> {
    timeout_at(deadline, read_frame_at(reader, layer))
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
}

pub(super) async fn send(
    writer: &mut (impl AsyncWrite + Unpin),
    frame: &mut Frame,
    context: &RequestContext,
) -> io::Result<()> {
    let layer = context.layer();
    super::receipts::project(frame, layer)?;
    let permit = context.write_permit(&frame.packet)?;
    timeout(WRITE_TIMEOUT, async {
        let Some(permit) = permit else {
            return write_frame_at(writer, frame, layer).await;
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
            return write_frame_at(writer, frame, layer).await;
        }
        // Only stalled writes need repeated checks. Never append a fault to a partial frame.
        tokio::select! {
            result = write_frame_at(writer, frame, layer) => result,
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
