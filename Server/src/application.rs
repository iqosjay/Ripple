use std::io;

use tokio::{net::TcpListener, signal};

use crate::{config::Config, demo, gateway::Gateway, network};

pub(crate) async fn run(config: Config) -> io::Result<()> {
    let acceptor = network::tls_acceptor(&config.cert, &config.key)?;
    let listener = TcpListener::bind(config.bind).await?;
    let services = if config.demo {
        Some(
            tokio::task::spawn_blocking(move || demo::start(config.media_dir, config.demo_direct))
                .await
                .map_err(io::Error::other)??,
        )
    } else {
        None
    };
    let gateway = if config.email {
        tokio::task::spawn_blocking(Gateway::email)
            .await
            .map_err(io::Error::other)??
    } else {
        Gateway::new(services)
    };
    let mode = if config.email {
        "email authentication"
    } else if config.mysql {
        "DEMO, MySQL Alice/Bob chat"
    } else if config.demo {
        "DEMO, volatile Alice/Bob chat"
    } else {
        "Hello and Ping only"
    };
    eprintln!(
        "Ripple listening on {} (TLS, {mode})",
        listener.local_addr()?
    );
    network::serve(listener, acceptor, gateway, shutdown_signal()).await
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
