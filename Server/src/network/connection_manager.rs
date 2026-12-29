use std::{io, time::Duration};

use tokio::{net::TcpStream, sync::watch, task::JoinSet, time::timeout};
use tokio_rustls::TlsAcceptor;

use super::{connection, websocket::Origin};
use crate::gateway::Gateway;

const MAX_CONNECTIONS: usize = 256;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) struct ConnectionManager {
    acceptor: TlsAcceptor,
    gateway: Gateway,
    origin: Option<Origin>,
    tasks: JoinSet<io::Result<()>>,
    stop: watch::Sender<()>,
}

impl ConnectionManager {
    pub(super) fn new(acceptor: TlsAcceptor, gateway: Gateway) -> io::Result<Self> {
        let (stop, _) = watch::channel(());
        Ok(Self {
            acceptor,
            gateway,
            origin: Origin::load()?,
            tasks: JoinSet::new(),
            stop,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    pub(super) fn can_accept(&self) -> bool {
        // Count incomplete TLS handshakes against the same budget as active clients.
        self.tasks.len() < MAX_CONNECTIONS
    }

    pub(super) fn spawn(&mut self, socket: TcpStream) {
        self.tasks.spawn(connection::handle(
            socket,
            self.acceptor.clone(),
            self.stop.subscribe(),
            self.gateway.clone(),
            self.origin.clone(),
        ));
    }

    pub(super) async fn reap_one(&mut self) {
        if let Some(Err(_)) = self.tasks.join_next().await {
            eprintln!("Connection task terminated unexpectedly");
        }
    }

    pub(super) async fn shutdown(mut self) {
        // Closing the sender wakes both handshakes and established connections.
        drop(self.stop);
        let drain = async { while self.tasks.join_next().await.is_some() {} };
        if timeout(DRAIN_TIMEOUT, drain).await.is_err() {
            self.tasks.shutdown().await;
        }
    }
}
