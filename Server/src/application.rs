use std::io;

use tokio::{net::TcpListener, signal};

use crate::{config::Config, gateway::Gateway, network};

pub(crate) async fn run(config: Config) -> io::Result<()> {
    let acceptor = network::tls_acceptor(&config.cert, &config.key)?;
    let listener = TcpListener::bind(config.bind).await?;
    let gateway = if config.email {
        tokio::task::spawn_blocking(Gateway::email)
            .await
            .map_err(io::Error::other)??
    } else {
        Gateway::default()
    };
    let mode = if config.email {
        "email authentication"
    } else {
        "Hello and Ping only"
    };
    eprintln!(
        "Ripple listening on {} (TLS, {mode})",
        listener.local_addr()?
    );
    tokio::select! {
        result = network::serve(listener, acceptor, gateway.clone(), shutdown_signal()) => result,
        () = gateway.deliver_profiles() => Err(io::Error::other("Profile delivery stopped")),
        () = gateway.deliver_bot() => Err(io::Error::other("Bot delivery stopped")),
        () = gateway.deliver_messages() => Err(io::Error::other("Private message delivery stopped")),
        () = gateway.deliver_call_records() => Err(io::Error::other("Call history delivery stopped")),
    }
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
