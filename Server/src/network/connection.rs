use std::{io, time::Duration};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    sync::watch,
    time::Instant,
};
use tokio_rustls::TlsAcceptor;

use super::{heartbeat::IDLE_TIMEOUT, transport};
use crate::gateway::{Gateway, RequestContext};

const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) async fn handle(
    socket: TcpStream,
    acceptor: TlsAcceptor,
    mut stop: watch::Receiver<()>,
    gateway: Gateway,
) -> io::Result<()> {
    // The handshake and the first complete frame share one deadline.
    let gateway = gateway.for_peer(socket.peer_addr()?.ip());
    let deadline = Instant::now() + HELLO_TIMEOUT;
    let mut tls = tokio::select! {
        _ = stop.changed() => return Ok(()),
        accepted = transport::accept(socket, acceptor, deadline) => accepted?,
    };
    // A failed or revoked write can leave sensitive bytes in the TLS buffer.
    exchange(&mut tls, &mut stop, deadline, gateway).await?;
    transport::close(&mut tls).await;
    Ok(())
}

async fn exchange<S>(
    stream: &mut S,
    stop: &mut watch::Receiver<()>,
    mut deadline: Instant,
    gateway: Gateway,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut context = RequestContext::default();
    let (mut reader, mut writer) = tokio::io::split(stream);
    loop {
        // Pushes must neither cancel a partially consumed frame nor restart its deadline.
        let layer = context.layer();
        let incoming = transport::read(&mut reader, deadline, layer);
        tokio::pin!(incoming);
        let frame = loop {
            tokio::select! {
                _ = stop.changed() => return Ok(()),
                result = &mut incoming => break result?,
                event = context.next_event() => {
                    let mut frame = event?;
                    transport::send(&mut writer, &mut frame, &context).await?;
                }
            }
        };
        let Some(frame) = frame else {
            return Ok(());
        };
        let (updated, mut reply) = gateway.handle(context, frame).await?;
        context = updated;
        transport::send(&mut writer, &mut reply.frame, &context).await?;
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
        let error = exchange(
            &mut server,
            &mut receiver,
            Instant::now(),
            Gateway::default(),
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
        exchange(
            &mut server,
            &mut receiver,
            Instant::now() + HELLO_TIMEOUT,
            Gateway::default(),
        )
        .await
        .unwrap();
    }
}
