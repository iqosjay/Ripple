use std::{fs, io, path::Path, sync::Arc, time::Duration};

use ripple_wire::{read_frame_at, rl::Frame, tls::server_config, write_frame_at};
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

pub(super) async fn write(
    writer: &mut (impl AsyncWrite + Unpin),
    frame: &mut Frame,
    layer: u32,
) -> io::Result<()> {
    super::receipts::project(frame, layer)?;
    timeout(WRITE_TIMEOUT, write_frame_at(writer, frame, layer))
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
}

pub(super) async fn close(stream: &mut (impl AsyncWrite + Unpin)) {
    let _ = timeout(CLOSE_TIMEOUT, stream.shutdown()).await;
}
