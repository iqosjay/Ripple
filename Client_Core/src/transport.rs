use crate::{Input, Output, Result, Status};
use ripple_wire::{
    codec,
    rl::{self, event::Payload as Event, frame::Packet, Frame},
    LAYER,
};
use std::{
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    sync::Notify,
    time::{timeout, timeout_at, Instant},
};
use tokio_rustls::{client::TlsStream, rustls::pki_types::ServerName, TlsConnector};
use zeroize::{Zeroize, Zeroizing};

const RPC: Duration = Duration::from_secs(15);

#[derive(Clone, Default)]
pub struct Signal {
    wake: Arc<Notify>,
    cancelled: Arc<AtomicBool>,
}
impl Signal {
    pub fn wake(&self) {
        self.wake.notify_one()
    }
    pub fn cancel_transfer(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.wake()
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

// A foreground command may wake the reader in the middle of the prefix or body.
// Retain progress across cancelled futures, including the original frame deadline.
#[derive(Default)]
struct Reader {
    prefix: [u8; 4],
    body: Zeroizing<Vec<u8>>,
    used: usize,
    deadline: Option<Instant>,
}
impl Reader {
    async fn read(&mut self, stream: &mut (impl AsyncRead + Unpin), limit: usize) -> Result<Frame> {
        loop {
            let target = if self.used < 4 {
                &mut self.prefix[self.used..]
            } else {
                &mut self.body[self.used - 4..]
            };
            let read = stream.read(target);
            let count = match self.deadline {
                Some(until) => timeout_at(until, read).await.map_err(|_| Status::Timeout)?,
                None => read.await,
            }
            .map_err(|_| Status::Io)?;
            if count == 0 {
                return Err(Status::Io);
            }
            self.deadline.get_or_insert_with(|| Instant::now() + RPC);
            self.used += count;
            if self.used == 4 {
                let len = codec::decode_length(self.prefix).map_err(|_| Status::Protocol)?;
                if len > limit {
                    return Err(Status::Protocol);
                }
                self.body.resize(len, 0);
            }
            if self.used == 4 + self.body.len() {
                let frame = codec::decode_body(&self.body).map_err(|_| Status::Protocol)?;
                self.body.zeroize();
                self.used = 0;
                self.deadline = None;
                return Ok(frame);
            }
        }
    }
}

/// Connection-local invalidations. A full refresh supersedes any individual revisions.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct ProfileChanges {
    pub access_changed: bool,
    pub revisions: std::collections::BTreeMap<i32, i64>,
}

impl ProfileChanges {
    pub fn is_empty(&self) -> bool {
        !self.access_changed && self.revisions.is_empty()
    }

    fn invalidate(&mut self) {
        self.revisions.clear();
        self.access_changed = true;
    }

    fn record(&mut self, id: i32, revision: i64) -> Result<()> {
        if id <= 0 || revision <= 0 {
            return Err(Status::Protocol);
        }
        if !self.access_changed {
            let current = self.revisions.entry(id).or_default();
            *current = revision.max(*current);
            if self.revisions.len() > 256 {
                self.invalidate();
            }
        }
        Ok(())
    }
}

pub(crate) struct Link<S> {
    stream: S,
    reader: Reader,
    next: u64,
    ready: bool,
    pub session: Vec<u8>,
    pub signal: Signal,
    pub limit: usize,
    pub inbox: bool,
    pub profiles: ProfileChanges,
    pub actions: crate::activity::PendingActions,
    pub groups: bool,
    pub calls: crate::calls::PendingCalls,
}

fn encode(mut frame: Frame) -> Result<Zeroizing<Vec<u8>>> {
    let encoded = codec::encode(&frame);
    if let Packet::Request(input) = &mut frame.packet {
        match input {
            Input::PasswordLogin(v) => v.password.zeroize(),
            Input::Register(v) => {
                v.code.zeroize();
                v.password.zeroize();
            }
            Input::ResetPassword(v) => {
                v.code.zeroize();
                v.password.zeroize();
            }
            Input::ResumeSession(v) => v.access_token.zeroize(),
            Input::RefreshSession(v) => v.refresh_token.zeroize(),
            _ => {}
        }
    }
    encoded.map(Zeroizing::new).map_err(|_| Status::Protocol)
}

impl Link<TlsStream<TcpStream>> {
    pub async fn connect(ip: &str, port: u16, ca: &[u8]) -> Result<Self> {
        let ip: IpAddr = ip.parse().map_err(|_| Status::Invalid)?;
        if ip.is_unspecified()
            || ip.is_multicast()
            || matches!(ip, IpAddr::V4(ip) if !matches!(ip.octets()[0], 1..=223))
        {
            return Err(Status::Invalid);
        }
        let config = ripple_wire::tls::client_config(ca).map_err(|_| Status::Tls)?;
        let stream = timeout(Duration::from_secs(10), async {
            let tcp = TcpStream::connect(SocketAddr::new(ip, port))
                .await
                .map_err(|_| Status::Io)?;
            tcp.set_nodelay(true).map_err(|_| Status::Io)?;
            TlsConnector::from(Arc::new(config))
                .connect(ServerName::IpAddress(ip.into()), tcp)
                .await
                .map_err(|_| Status::Tls)
        })
        .await
        .map_err(|_| Status::Timeout)??;
        Ok(Self::new(stream))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Link<S> {
    pub(super) fn new(stream: S) -> Self {
        Self {
            stream,
            reader: Default::default(),
            next: 0,
            ready: true,
            session: vec![],
            signal: Default::default(),
            limit: codec::MAX_FRAME_BYTES,
            inbox: false,
            profiles: Default::default(),
            actions: Default::default(),
            groups: false,
            calls: Default::default(),
        }
    }

    fn event(&mut self, event: rl::Event) -> Result<()> {
        if self.session.is_empty() {
            return Err(Status::Protocol);
        }
        match event {
            Event::ChatAction(v) => self.actions.record(v)?,
            Event::Call(event) => self.calls.push(event)?,
            Event::ProfileChanged(v) => self.profiles.record(v.user_id, v.revision)?,
            Event::ProfileAccessChanged(_) => self.profiles.invalidate(),
            Event::InboxChanged(_) => self.inbox = true,
            Event::GroupListChanged(_) => self.groups = true,
            Event::Revoked(v) if v.session_id == self.session => return Err(Status::Rejected),
            Event::Revoked(_) => {}
            // Pull authoritative pages by cursor. A burst needs only one wake per stream.
            Event::Sync(v) if v.sync_seq > 0 && v.update.is_some() => {
                self.inbox = true;
                self.groups = true;
            }
            _ => return Err(Status::Protocol),
        }
        Ok(())
    }

    async fn exchange(&mut self, packet: Packet) -> Result<Packet> {
        self.next = self.next.checked_add(1).ok_or(Status::Protocol)?;
        let requesting_code = matches!(
            packet,
            Packet::Request(Input::RegistrationCode(_) | Input::PasswordResetCode(_))
        );
        let bytes = encode(Frame {
            request_id: self.next,
            packet,
        })?;
        if !self.ready {
            return Err(Status::Io);
        }
        if bytes.len() > self.limit + codec::PREFIX_BYTES {
            return Err(Status::Invalid);
        }
        self.ready = false;
        let deadline = if requesting_code {
            Duration::from_secs(45)
        } else {
            RPC
        };
        let answer = timeout(deadline, async {
            self.stream
                .write_all(&bytes)
                .await
                .map_err(|_| Status::Io)?;
            self.stream.flush().await.map_err(|_| Status::Io)?;
            drop(bytes);
            loop {
                let frame = self.reader.read(&mut self.stream, self.limit).await?;
                match frame.packet {
                    Packet::Event(e) => self.event(e)?,
                    packet if frame.request_id == self.next => return Ok(packet),
                    _ => return Err(Status::Protocol),
                }
            }
        })
        .await
        .map_err(|_| Status::Timeout)??;
        self.ready = true;
        Ok(answer)
    }

    pub async fn ping(&mut self) -> Result<()> {
        match self.exchange(Packet::Ping(rl::Ping {})).await? {
            Packet::Pong(p) if p.server_time > 0 => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub async fn call(&mut self, input: Input) -> Result<Output> {
        let method = ripple_wire::request_method(&input);
        let packet = match input {
            Input::Hello(query) => Packet::InvokeWithLayer(rl::RlInvokeWithLayer {
                layer: LAYER,
                query,
            }),
            input => Packet::Request(input),
        };
        match self.exchange(packet).await? {
            Packet::Response(output) if method.accepts(&output) => Ok(output),
            _ => {
                self.ready = false;
                Err(Status::Protocol)
            }
        }
    }

    pub async fn shutdown(&mut self) {
        let _ = timeout(Duration::from_secs(1), self.stream.shutdown()).await;
    }

    // A cancelled select branch retains the prefix, partial body and original deadline.
    pub async fn receive_event(&mut self) -> Result<()> {
        if !self.ready {
            return Err(Status::Io);
        }
        let frame = self.reader.read(&mut self.stream, self.limit).await;
        self.ready = false;
        let Packet::Event(event) = frame?.packet else {
            return Err(Status::Protocol);
        };
        self.event(event)?;
        self.ready = true;
        Ok(())
    }

    pub async fn wait(&mut self, millis: u64) -> Result<bool> {
        if !self.ready {
            return Err(Status::Io);
        }
        if self.actions.take_wake()
            || self.inbox
            || self.groups
            || !self.profiles.is_empty()
            || !self.calls.is_empty()
        {
            return Ok(false);
        }
        let signal = self.signal.clone();
        tokio::select! {
            biased;
            _ = signal.wake.notified() => Ok(false),
            result = self.receive_event() => result.map(|()| false),
            _ = tokio::time::sleep(Duration::from_millis(millis)) => Ok(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[tokio::test]
    async fn wake_does_not_lose_a_partial_prefix_or_body() {
        let frame = Frame {
            request_id: 7,
            packet: Packet::Pong(rl::Pong { server_time: 1 }),
        };
        let bytes = codec::encode(&frame).unwrap();
        for offset in 1..bytes.len() {
            let (mut input, mut output) = duplex(128);
            output.write_all(&bytes[..offset]).await.unwrap();
            let mut reader = Reader::default();
            let signal = Signal::default();
            let waiting = signal.clone();
            // Poll the actual reader until it runs out of data, then interrupt it.
            tokio::select! {
                biased;
                _=reader.read(&mut input,128)=>panic!("unexpected complete frame"),
                _=async{signal.wake(); waiting.wake.notified().await}=>{}
            }
            assert_eq!(reader.used, offset);
            assert!(reader.deadline.is_some());
            output.write_all(&bytes[offset..]).await.unwrap();
            output.write_all(&bytes).await.unwrap();
            for _ in 0..2 {
                assert_eq!(reader.read(&mut input, 128).await.unwrap(), frame);
                assert!(reader.deadline.is_none());
            }
        }
    }

    #[tokio::test]
    async fn refuses_length_over_negotiated_limit_before_allocating() {
        let mut reader = Reader::default();
        let prefix = 1025u32.to_be_bytes();
        assert_eq!(
            reader.read(&mut prefix.as_slice(), 1024).await,
            Err(Status::Protocol)
        );
        assert!(reader.body.is_empty());
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn invalidation_supersedes_revisions_and_bounds_the_pending_set() {
        let mut hints = ProfileChanges::default();
        assert_eq!(hints.record(0, 1), Err(Status::Protocol));
        assert_eq!(hints.record(7, -1), Err(Status::Protocol));
        for value in [4, 3, 6, 6, 2] {
            hints.record(7, value).unwrap();
        }
        assert_eq!(hints.revisions[&7], 6);
        for id in 1..=257 {
            hints.record(id, 1).unwrap();
        }
        hints.record(7, 15).unwrap();
        assert!(hints.access_changed && hints.revisions.is_empty());
        let _ = std::mem::take(&mut hints);
        assert!(hints.is_empty());
    }
}
