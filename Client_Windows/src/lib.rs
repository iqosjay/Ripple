use std::{
    fs::File,
    io::{self, Read},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use clap::{Parser, Subcommand};
use ripple_wire::tls;
use tokio::{io::AsyncWriteExt, net::TcpStream, time::timeout};
use tokio_rustls::{rustls::pki_types::ServerName, TlsConnector};

mod attachment;
mod console;
mod demo;
mod login;
mod probe;
mod viewer;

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
        /// Server IP address and port, for example 192.168.1.10:7443.
        #[arg(long)]
        server: SocketAddr,
        /// PEM certificate of the trusted CA for this server.
        #[arg(long)]
        ca: PathBuf,
    },
    /// Register or sign in with email. Restore this Windows user’s saved session.
    Login {
        /// Server IP address and port, for example 192.168.1.10:7443.
        #[arg(long)]
        server: SocketAddr,
        /// PEM certificate of the trusted CA for this server.
        #[arg(long)]
        ca: PathBuf,
    },
    /// Sign in to an isolated demo server and chat with the other test account.
    Demo {
        #[arg(long)]
        server: SocketAddr,
        #[arg(long)]
        ca: PathBuf,
        #[arg(long, ignore_case = true, value_parser = ["Alice", "Bob"])]
        user: String,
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
        Command::Probe { server, ca }
        | Command::Login { server, ca }
        | Command::Demo { server, ca, .. } => (*server, ca),
    };
    if server.port() == 0
        || server.ip().is_unspecified()
        || server.ip().is_multicast()
        || matches!(server.ip(), std::net::IpAddr::V4(ip) if !matches!(ip.octets()[0], 1..=223))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a unicast IP and port 1-65535",
        ));
    }
    let ca = read_ca(ca)?;
    let mode = match command {
        Command::Probe { .. } => Mode::Probe,
        Command::Login { .. } => Mode::Email,
        Command::Demo { user, .. } => Mode::Demo(user),
    };
    connect(server, &ca, mode).await
}

enum Mode {
    Probe,
    Email,
    Demo(String),
}

pub async fn run_email() -> io::Result<()> {
    let server = SocketAddr::from(([139, 155, 144, 91], 7444));
    let ca = include_bytes!("../../Client_Android/app/src/main/res/raw/email_ca.crt");
    connect(server, ca, Mode::Email).await
}

async fn connect(server: SocketAddr, ca: &[u8], mode: Mode) -> io::Result<()> {
    let connector = TlsConnector::from(Arc::new(tls::client_config(ca)?));
    let mut vault = match mode {
        Mode::Email => Some(login::Vault::open(server, ca)?),
        _ => None,
    };
    let device = vault.as_ref().map_or_else(uuid::Uuid::new_v4, |v| v.device);
    let name = ServerName::IpAddress(server.ip().into());
    let started = Instant::now();
    let mut stream = timeout(Duration::from_secs(10), async {
        let socket = TcpStream::connect(server).await?;
        socket.set_nodelay(true)?;
        connector.connect(name, socket).await
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "TCP or TLS connection timed out"))??;
    let connect_time = started.elapsed();

    let report = timeout(
        Duration::from_secs(15),
        probe::exchange(&mut stream, device),
    )
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Hello or Ping timed out"))??;
    println!(
        "Connected to {server} over TLS 1.3 (AES-256-GCM) in {} ms",
        connect_time.as_millis()
    );
    println!(
        "Ripple v{} | frame limit {} bytes | heartbeat {} ms | Ping {:.2} ms",
        report.hello.selected_version,
        report.hello.max_frame_bytes,
        report.hello.heartbeat_interval_ms,
        report.round_trip.as_secs_f64() * 1000.0
    );
    let result = match mode {
        Mode::Probe => {
            println!(
                "Message events {} | Profiles {}",
                report.hello.supports_message_events, report.hello.supports_profiles
            );
            Ok(())
        }
        Mode::Email => {
            login::run(
                &mut stream,
                report.hello.heartbeat_interval_ms,
                vault.as_mut().expect("email vault"),
            )
            .await
        }
        Mode::Demo(user) => demo::run(&mut stream, &user, report.hello).await,
    };
    let _ = timeout(Duration::from_secs(1), stream.shutdown()).await;
    result
}
