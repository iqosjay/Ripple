use std::{io, net::IpAddr, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader},
    net::TcpStream,
    sync::watch,
    time::{timeout_at, Instant},
};
use tokio_rustls::TlsAcceptor;

use super::{heartbeat::IDLE_TIMEOUT, transport, websocket};
use crate::gateway::{Gateway, RequestContext};

const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) async fn handle(
    socket: TcpStream,
    acceptor: TlsAcceptor,
    mut stop: watch::Receiver<()>,
    gateway: Gateway,
    origin: Option<websocket::Origin>,
) -> io::Result<()> {
    // The handshake and the first complete frame share one deadline.
    let peer = socket.peer_addr()?.ip();
    let deadline = Instant::now() + HELLO_TIMEOUT;
    let mut tls = tokio::select! {
        _ = stop.changed() => return Ok(()),
        accepted = transport::accept(socket, acceptor, deadline) => accepted?,
    };
    // A failed or revoked write can leave sensitive bytes in the TLS buffer.
    route(&mut tls, &mut stop, deadline, gateway, peer, origin).await?;
    transport::close(&mut tls).await;
    Ok(())
}

pub(super) async fn route<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    stop: &mut watch::Receiver<()>,
    deadline: Instant,
    gateway: Gateway,
    peer: IpAddr,
    origin: Option<websocket::Origin>,
) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    if let Some(origin) = origin {
        // Native length prefixes always start with zero. Peek without consuming either format.
        let is_upgrade = tokio::select! {
            _ = stop.changed() => return Ok(()),
            result = timeout_at(deadline, stream.fill_buf()) =>
                result.map_err(|_| io::ErrorKind::TimedOut)??.first() == Some(&b'G'),
        };
        if is_upgrade {
            let (mut reader, mut writer, remote) = tokio::select! {
                _ = stop.changed() => return Ok(()),
                result = timeout_at(deadline, websocket::accept(stream, peer, origin)) =>
                    result.map_err(|_| io::ErrorKind::TimedOut)??,
            };
            exchange(
                &mut reader,
                &mut writer,
                stop,
                deadline,
                gateway.for_peer(remote),
            )
            .await?;
            websocket::close(&mut writer).await;
            return Ok(());
        }
    }
    let (mut reader, mut writer) = tokio::io::split(stream);
    exchange(
        &mut reader,
        &mut writer,
        stop,
        deadline,
        gateway.for_peer(peer),
    )
    .await
}

async fn exchange(
    reader: &mut impl transport::FrameReader,
    writer: &mut impl transport::FrameWriter,
    stop: &mut watch::Receiver<()>,
    mut deadline: Instant,
    gateway: Gateway,
) -> io::Result<()> {
    let mut context = RequestContext::default();
    loop {
        // Pushes must neither cancel a partially consumed frame nor restart its deadline.
        let layer = context.layer();
        let incoming = timeout_at(deadline, reader.read_rl(layer));
        tokio::pin!(incoming);
        let frame = loop {
            tokio::select! {
                _ = stop.changed() => return Ok(()),
                result = &mut incoming => break result.map_err(|_| io::ErrorKind::TimedOut)??,
                event = context.next_event() => {
                    let mut frame = event?;
                    transport::send(writer, &mut frame, &context).await?;
                }
            }
        };
        let Some(frame) = frame else {
            return Ok(());
        };
        let (updated, mut reply) = gateway.handle(context, frame).await?;
        context = updated;
        transport::send(writer, &mut reply.frame, &context).await?;
        if reply.close {
            return Ok(());
        }
        deadline = Instant::now() + IDLE_TIMEOUT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, AsyncWriteExt};

    #[tokio::test]
    async fn partial_header_cannot_hold_a_connection_past_hello_timeout() {
        let (mut client, mut server) = duplex(64);
        let (_stop, mut receiver) = watch::channel(());
        client.write_all(&[0, 0]).await.unwrap();
        let error = route(
            &mut server,
            &mut receiver,
            Instant::now(),
            Gateway::default(),
            [127, 0, 0, 1].into(),
            None,
        )
        .await
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[tokio::test]
    async fn shutdown_interrupts_idle_reader() {
        let (_client, mut server) = duplex(64);
        let (stop, mut receiver) = watch::channel(());
        drop(stop);
        route(
            &mut server,
            &mut receiver,
            Instant::now() + HELLO_TIMEOUT,
            Gateway::default(),
            [127, 0, 0, 1].into(),
            None,
        )
        .await
        .unwrap();
    }
}
