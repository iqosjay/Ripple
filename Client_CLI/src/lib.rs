use std::{
    fs::File,
    io::{self, IsTerminal, Read},
    net::SocketAddr,
    path::{Path, PathBuf},
};

use clap::{Parser, Subcommand};
use ripple_client_core::{rl, AsyncClient, Status};

mod attachment;
mod call;
pub use call::call_summary;
#[cfg(test)]
mod connection_tests;
mod console;
mod language;
#[cfg(target_os = "linux")]
mod linux;
mod login;
mod strings;
mod viewer;

#[cfg(target_os = "linux")]
pub use {attachment::desktop as desktop_media, login::DesktopVault};

#[cfg(windows)]
const PLATFORM: rl::Platform = rl::Platform::WindowsCli;
#[cfg(target_os = "linux")]
const PLATFORM: rl::Platform = rl::Platform::LinuxCli;

#[derive(Parser)]
#[command(version, about = "Ripple command line client")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Verify TLS and exchange Hello and Ping without logging in.
    Probe {
        /// Server IP address and port, for example 192.168.1.10:7444.
        #[arg(long)]
        server: SocketAddr,
        /// PEM certificate of the trusted CA for this server.
        #[arg(long)]
        ca: PathBuf,
    },
    /// Register or sign in with email. Restore the current user's saved session.
    Login {
        /// Server IP address and port, for example 192.168.1.10:7444.
        #[arg(long)]
        server: SocketAddr,
        /// PEM certificate of the trusted CA for this server.
        #[arg(long)]
        ca: PathBuf,
    },
}

fn read_ca(path: &Path) -> io::Result<Vec<u8>> {
    const MAX_CA_SIZE: u64 = 64 * 1024;
    let mut ca = Vec::new();
    File::open(path)?
        .take(MAX_CA_SIZE + 1)
        .read_to_end(&mut ca)?;
    if ca.len() as u64 > MAX_CA_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "CA file exceeds 64 KiB",
        ));
    }
    Ok(ca)
}

pub async fn run_cli() -> io::Result<()> {
    let command = Args::parse().command;
    let (server, ca) = match &command {
        Command::Probe { server, ca } | Command::Login { server, ca } => (*server, ca),
    };
    let ca = read_ca(ca)?;
    let mode = match command {
        Command::Probe { .. } => Mode::Probe,
        Command::Login { .. } => Mode::Email,
    };
    connect(server, &ca, mode).await
}

enum Mode {
    Probe,
    Email,
}

pub async fn run_email() -> io::Result<()> {
    let server = SocketAddr::from(([139, 155, 144, 91], 7444));
    let ca = include_bytes!("../../Client_Android/app/src/main/res/raw/email_ca.crt");
    connect(server, ca, Mode::Email).await
}

async fn connect(server: SocketAddr, ca: &[u8], mode: Mode) -> io::Result<()> {
    if matches!(mode, Mode::Email) && io::stdin().is_terminal() && io::stdout().is_terminal() {
        language::initialize();
    }
    let mut vault = match mode {
        Mode::Email => Some(login::Vault::open(server, ca)?),
        _ => None,
    };
    let device = vault.as_ref().map_or_else(uuid::Uuid::new_v4, |v| v.device);
    let mut core = AsyncClient::open(
        &server.ip().to_string(),
        server.port(),
        ca,
        device.as_bytes(),
        PLATFORM,
    )
    .await
    .map_err(connection_error)?;
    let hello = core.hello();
    println!(
        "Connected to {server} over TLS 1.3 (AES-256-GCM) in {} ms",
        core.connect_time().as_millis()
    );
    println!(
        "Ripple RL layer {} | frame limit {} bytes | heartbeat {} ms | Ping {:.2} ms",
        hello.layer,
        hello.max_frame_bytes,
        hello.heartbeat_interval_ms,
        core.ping_time().as_secs_f64() * 1000.0
    );
    let result = match vault.as_mut() {
        None => {
            println!(
                "Message events {} | Profiles {}",
                hello.supports_message_events, hello.supports_profiles
            );
            Ok(())
        }
        Some(vault) => login::run(&mut core, vault).await,
    };
    core.shutdown().await;
    result
}

pub fn report_connection_error(error: &io::Error) {
    eprintln!("Ripple · {} · {error}", strings::ended_error());
    if io::stdin().is_terminal() {
        eprintln!("{}", strings::enter_close());
        let _ = io::stdin().read_line(&mut String::new());
    }
}

fn connection_error(status: Status) -> io::Error {
    let (kind, message) = match status {
        Status::Invalid => (
            io::ErrorKind::InvalidInput,
            "Invalid server address or input.",
        ),
        Status::Pending => (
            io::ErrorKind::ConnectionAborted,
            strings::waiting_confirmation(),
        ),
        Status::Io => (io::ErrorKind::ConnectionAborted, "Connection lost."),
        Status::Tls => (
            io::ErrorKind::InvalidData,
            "TLS connection or certificate verification failed.",
        ),
        Status::Timeout => (io::ErrorKind::TimedOut, "Connection timed out."),
        Status::Protocol => (io::ErrorKind::InvalidData, "Unexpected server response."),
        Status::Rejected => (
            io::ErrorKind::PermissionDenied,
            "Session rejected. Sign in again.",
        ),
        _ => (io::ErrorKind::Other, "Request failed."),
    };
    io::Error::new(kind, message)
}
