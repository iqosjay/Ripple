use std::{io, time::Duration};

use ripple_wire::{read_frame, write_frame};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    signal,
    sync::watch,
    task::JoinSet,
    time::{timeout, timeout_at, Instant},
};
use tokio_rustls::TlsAcceptor;

use crate::{demo, rpc::Connection};

const MAX_CONNECTIONS: usize = 256;
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) async fn serve(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    demo: Option<demo::Server>,
) -> io::Result<()> {
    let mut clients = JoinSet::<io::Result<()>>::new();
    let (stop, _) = watch::channel(());
    let signal = shutdown_signal();
    tokio::pin!(signal);
    let result = loop {
        tokio::select! {
            biased;
            result = &mut signal => break result,
            Some(result) = clients.join_next(), if !clients.is_empty() => {
                if result.is_err() {
                    eprintln!("Connection task terminated unexpectedly");
                }
            },
            // Count in-progress TLS handshakes against the same budget as active clients.
            incoming = listener.accept(), if clients.len() < MAX_CONNECTIONS => {
                match incoming {
                    Ok((socket, _)) => {
                        clients.spawn(handle(socket, acceptor.clone(), stop.subscribe(), demo.clone()));
                    }
                    Err(e) if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset
                    ) => continue,
                    Err(e) => break Err(e),
                }
            }
        }
    };

    drop(listener);
    drop(stop);
    let drain = async { while clients.join_next().await.is_some() {} };
    if timeout(DRAIN_TIMEOUT, drain).await.is_err() {
        clients.shutdown().await;
    }
    result
}

async fn shutdown_signal() -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;
        tokio::select! {
            result = signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    {
        signal::ctrl_c().await
    }
}

async fn handle(
    socket: TcpStream,
    acceptor: TlsAcceptor,
    mut stop: watch::Receiver<()>,
    demo: Option<demo::Server>,
) -> io::Result<()> {
    socket.set_nodelay(true)?;
    let deadline = Instant::now() + HELLO_TIMEOUT;
    let mut tls = tokio::select! {
        _ = stop.changed() => return Ok(()),
        accepted = timeout_at(deadline, acceptor.accept(socket)) => accepted.map_err(|_| io::ErrorKind::TimedOut)??,
    };
    let result = exchange(&mut tls, &mut stop, deadline, demo).await;
    let _ = timeout(CLOSE_TIMEOUT, tls.shutdown()).await;
    result
}

async fn exchange<S>(
    stream: &mut S,
    stop: &mut watch::Receiver<()>,
    mut deadline: Instant,
    demo: Option<demo::Server>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut state = Connection::new(demo);
    let (mut reader, mut writer) = tokio::io::split(stream);
    loop {
        // Pushes must neither cancel a partially consumed frame nor restart its deadline.
        let incoming = timeout_at(deadline, read_frame(&mut reader));
        tokio::pin!(incoming);
        let frame = loop {
            tokio::select! {
                _ = stop.changed() => return Ok(()),
                result = &mut incoming => break result.map_err(|_| io::ErrorKind::TimedOut)??,
                event = state.next_event() => {
                    timeout(WRITE_TIMEOUT, write_frame(&mut writer, &event?))
                        .await.map_err(|_| io::ErrorKind::TimedOut)??;
                }
            }
        };
        let Some(frame) = frame else {
            return Ok(());
        };
        let reply = state.dispatch(frame)?;
        timeout(WRITE_TIMEOUT, write_frame(&mut writer, &reply.frame))
            .await
            .map_err(|_| io::ErrorKind::TimedOut)??;
        if reply.close {
            return Ok(());
        }
        deadline = Instant::now() + IDLE_TIMEOUT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn partial_header_cannot_hold_a_connection_past_hello_timeout() {
        let (mut client, mut server) = duplex(64);
        let (_stop, mut receiver) = watch::channel(());
        client.write_all(&[0, 0]).await.unwrap();
        let error = exchange(&mut server, &mut receiver, Instant::now(), None)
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
            None,
        )
        .await
        .unwrap();
    }
}
