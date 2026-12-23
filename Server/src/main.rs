mod demo;
mod rpc;
mod transport;

use std::{fs, io, net::SocketAddr, path::PathBuf, sync::Arc};

use clap::Parser;
use ripple_wire::tls::server_config;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

#[derive(Parser)]
#[command(version, about = "Ripple v1 TLS server")]
struct Options {
    /// Local IP address and TCP port.
    #[arg(long)]
    bind: SocketAddr,

    /// PEM certificate chain, leaf first.
    #[arg(long)]
    cert: PathBuf,

    /// PEM private key for the leaf certificate.
    #[arg(long)]
    key: PathBuf,

    /// Enable isolated Alice/Bob sign-in and in-memory text chat for local testing.
    #[arg(long)]
    demo: bool,
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let options = Options::parse();
    let demo = options.demo.then(demo::Server::start).transpose()?;
    let config = server_config(&fs::read(options.cert)?, &fs::read(options.key)?)?;
    let listener = TcpListener::bind(options.bind).await?;
    let mode = if options.demo {
        "DEMO, volatile Alice/Bob chat"
    } else {
        "Hello and Ping only"
    };
    eprintln!(
        "Ripple listening on {} (TLS, {mode})",
        listener.local_addr()?
    );
    transport::serve(listener, TlsAcceptor::from(Arc::new(config)), demo).await
}
