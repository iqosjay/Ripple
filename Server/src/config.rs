use std::{net::SocketAddr, path::PathBuf};

use clap::Parser;

#[derive(Parser)]
#[command(version, about = "Ripple v1 TLS server")]
pub(crate) struct Config {
    /// Local IP address and TCP port.
    #[arg(long)]
    pub(crate) bind: SocketAddr,

    /// PEM certificate chain, leaf first.
    #[arg(long)]
    pub(crate) cert: PathBuf,

    /// PEM private key for the leaf certificate.
    #[arg(long)]
    pub(crate) key: PathBuf,

    /// Enable isolated Alice/Bob sign-in and in-memory chat for local testing.
    #[arg(long)]
    pub(crate) demo: bool,
}
