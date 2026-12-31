use crate::{
    classify, ensure, rl, transport::Link, valid_uuid, Input, Output, Result, Signal, Status,
};
use std::time::{Duration, Instant};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};
use tokio_rustls::client::TlsStream;
use zeroize::Zeroizing;

/// Async protocol session for callers with an existing Tokio runtime.
pub struct AsyncClient<S = TlsStream<TcpStream>> {
    pub(super) link: Link<S>,
    connect_time: Duration,
    ping_time: Duration,
    hello: rl::HelloResponse,
    pub(super) id: i32,
    pub(super) email: Zeroizing<String>,
    pub(super) access: Zeroizing<Vec<u8>>,
    pub(super) refresh: Zeroizing<Vec<u8>>,
    pub(super) retry: u32,
    pub(super) error: Option<rl::ErrorCode>,
    pub(super) private: crate::private::Device,
    pub(super) delivery: Option<crate::delivery::Store>,
    pub(super) endpoint: [u8; 32],
}

impl AsyncClient {
    pub async fn open(
        ip: &str,
        port: u16,
        ca: &[u8],
        device: &[u8],
        platform: rl::Platform,
    ) -> Result<Self> {
        ensure(port > 0 && !ca.is_empty() && ca.len() <= 65536)?;
        validate_device(device, platform)?;
        let started = Instant::now();
        let link = Link::connect(ip, port, ca).await?;
        let mut client = Self::negotiate(link, started.elapsed(), device, platform).await?;
        use sha2::{Digest, Sha256};
        client.endpoint = Sha256::new()
            .chain_update(ip.as_bytes())
            .chain_update(port.to_be_bytes())
            .chain_update(ca)
            .chain_update(device)
            .chain_update((platform as i32).to_be_bytes())
            .finalize()
            .into();
        Ok(client)
    }
}

fn validate_device(device: &[u8], platform: rl::Platform) -> Result<()> {
    ensure(valid_uuid(device) && platform.supports_hello())
}

#[cfg(any(test, feature = "test-transport"))]
impl AsyncClient<tokio::io::DuplexStream> {
    pub async fn open_test_stream(
        stream: tokio::io::DuplexStream,
        device: &[u8],
        platform: rl::Platform,
    ) -> Result<Self> {
        validate_device(device, platform)?;
        Self::negotiate(Link::new(stream), Duration::ZERO, device, platform).await
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    async fn negotiate(
        link: Link<S>,
        connect_time: Duration,
        device: &[u8],
        platform: rl::Platform,
    ) -> Result<Self> {
        let mut client = Self {
            link,
            connect_time,
            ping_time: Duration::ZERO,
            hello: Default::default(),
            id: 0,
            email: Default::default(),
            access: Default::default(),
            refresh: Default::default(),
            retry: 0,
            error: None,
            private: Default::default(),
            delivery: None,
            endpoint: [0; 32],
        };
        let hello = client
            .invoke::<rl::rpc::Hello>(rl::HelloRequest {
                device: Some(rl::Device {
                    device_id: device.to_vec(),
                    platform: platform as i32,
                }),
                client_version: match platform {
                    rl::Platform::WindowsCli | rl::Platform::LinuxCli => "0.1.1",
                    _ => env!("CARGO_PKG_VERSION"),
                }
                .into(),
                supports_message_events: true,
            })
            .await?;
        if hello.layer != ripple_wire::LAYER
            || hello.server_time <= 0
            || hello.heartbeat_interval_ms == 0
            || !(1..=ripple_wire::MAX_FRAME_BYTES).contains(&(hello.max_frame_bytes as usize))
        {
            return Err(Status::Protocol);
        }
        client.link.limit = hello.max_frame_bytes as usize;
        client.hello = hello;
        client.ping_time = client.ping().await?;
        Ok(client)
    }

    pub fn hello(&self) -> &rl::HelloResponse {
        &self.hello
    }

    pub fn connect_time(&self) -> Duration {
        self.connect_time
    }

    pub fn ping_time(&self) -> Duration {
        self.ping_time
    }

    pub async fn ping(&mut self) -> Result<Duration> {
        let started = Instant::now();
        self.link.ping().await?;
        Ok(started.elapsed())
    }

    pub async fn receive_event(&mut self) -> Result<()> {
        self.link.receive_event().await
    }

    pub async fn shutdown(&mut self) {
        self.link.shutdown().await;
    }

    pub fn error_code(&self) -> Option<rl::ErrorCode> {
        self.error
    }

    /// Return typed business errors intact for interactive clients.
    pub async fn request(&mut self, input: Input) -> Result<Output> {
        let history_room = match &input {
            Input::GetHistory(r) if crate::is_private_chat(r.conversation_id) => {
                Some(r.conversation_id)
            }
            _ => None,
        };
        let mut output = self.protected_request(input).await?;
        self.load_grants(&output).await?;
        self.unprotect(&mut output)?;
        if let (Some(room), Some(store), Output::GetHistory(page)) =
            (history_room, &mut self.delivery, &output)
        {
            store.history(room, page)?;
        }
        Ok(output)
    }

    pub(super) async fn transport_request(&mut self, input: Input) -> Result<Output> {
        self.retry = 0;
        self.error = None;
        let output = self.link.call(input).await?;
        if let Output::Error(error) = &output {
            self.retry = error.retry_after_ms;
            self.error = rl::ErrorCode::try_from(error.code).ok();
        } else if matches!(output, Output::Logout(_)) {
            self.clear_session();
        }
        Ok(output)
    }

    /// The RL declaration determines both the request and the only valid success type.
    pub async fn invoke<R: rl::Rpc>(&mut self, input: R::Input) -> Result<R::Output> {
        let output = self.call(R::request(input)).await?;
        R::response(output).ok_or(Status::Protocol)
    }

    pub async fn call(&mut self, input: Input) -> Result<Output> {
        let output = self.request(input).await?;
        if let Output::Error(error) = output {
            return Err(classify(&error));
        }
        Ok(output)
    }

    pub fn retry_after_ms(&self) -> u32 {
        self.retry
    }
    pub fn signal(&self) -> Signal {
        self.link.signal.clone()
    }
    pub fn supports_profiles(&self) -> bool {
        self.hello.supports_profiles
    }
    pub fn supports_message_events(&self) -> bool {
        self.hello.supports_message_events
    }
    pub fn supports_group_profiles(&self) -> bool {
        self.hello.supports_group_profiles
    }
    pub fn take_inbox_change(&mut self) -> bool {
        std::mem::take(&mut self.link.inbox)
    }
    pub fn take_profile_changes(&mut self) -> crate::ProfileChanges {
        std::mem::take(&mut self.link.profiles)
    }

    pub fn take_group_change(&mut self) -> bool {
        std::mem::take(&mut self.link.groups)
    }
}
