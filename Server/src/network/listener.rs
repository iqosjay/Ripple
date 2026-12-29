use std::{future::Future, io};

use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::connection_manager::ConnectionManager;
use crate::gateway::Gateway;

pub(crate) async fn serve(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    gateway: Gateway,
    shutdown: impl Future<Output = io::Result<()>>,
) -> io::Result<()> {
    let mut clients = ConnectionManager::new(acceptor, gateway)?;
    tokio::pin!(shutdown);
    let result = loop {
        tokio::select! {
            biased;
            result = &mut shutdown => break result,
            () = clients.reap_one(), if !clients.is_empty() => {}
            incoming = listener.accept(), if clients.can_accept() => {
                match incoming {
                    Ok((socket, _)) => clients.spawn(socket),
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
    clients.shutdown().await;
    result
}
