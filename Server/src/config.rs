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

    /// Enable isolated Alice/Bob sign-in for local testing.
    #[arg(long)]
    pub(crate) demo: bool,

    /// Use real email verification via a dedicated MySQL schema and Tencent SES.
    #[arg(long, conflicts_with_all = ["demo", "mysql", "media_dir"])]
    pub(crate) email: bool,

    /// Persist demo messages in a migrated local database using RIPPLE_MYSQL_URL.
    #[arg(long, requires_all = ["demo", "media_dir"])]
    pub(crate) mysql: bool,

    /// Private directory for the attachments belonging to this database.
    #[arg(long, requires = "mysql")]
    pub(crate) media_dir: Option<PathBuf>,
}
