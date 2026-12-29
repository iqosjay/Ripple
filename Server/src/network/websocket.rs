//! WebSocket upgrades on the existing TLS port. Each binary message contains one RL body.
use std::{env, io, net::IpAddr, time::Duration};

use futures_util::{
    stream::{SplitSink, SplitStream},
    SinkExt, StreamExt,
};
use ripple_wire::{
    codec,
    rl::{self, Frame},
    MAX_FRAME_BYTES,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::timeout,
};
use tokio_tungstenite::{
    accept_hdr_async_with_config,
    tungstenite::{
        handshake::server::{ErrorResponse, Request, Response},
        http::{HeaderValue, StatusCode, Uri},
        protocol::WebSocketConfig,
        Bytes, Message,
    },
    WebSocketStream,
};

use super::transport::{FrameReader, FrameWriter};

#[cfg(test)]
mod tests;

const PATH: &str = "/ripple/web/rpc";
const PROTOCOL: &str = "ripple.rl";

#[derive(Clone)]
pub(super) struct Origin {
    value: String,
    authority: String,
}

impl Origin {
    pub(super) fn load() -> io::Result<Option<Self>> {
        match env::var("RIPPLE_WEB_ORIGIN") {
            Ok(value) => Self::parse(value).map(Some),
            Err(env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(io::ErrorKind::InvalidInput.into()),
        }
    }

    fn parse(value: String) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "invalid RIPPLE_WEB_ORIGIN");
        let uri: Uri = value.parse().map_err(|_| invalid())?;
        let authority = uri.authority().ok_or_else(invalid)?;
        if value.strip_prefix("https://") != Some(authority.as_str())
            || authority.as_str().contains(['@', '*'])
            || authority.host().is_empty()
            || authority.as_str() != authority.host() && authority.port_u16().unwrap_or(0) == 0
        {
            return Err(invalid());
        }
        Ok(Self {
            value,
            authority: authority.to_string(),
        })
    }

    fn peer(&self, request: &Request, peer: IpAddr) -> Option<IpAddr> {
        let headers = request.headers();
        let matches = |key: &str, value: &str| {
            let mut values = headers.get_all(key).iter();
            values
                .next()
                .is_some_and(|v| v.as_bytes() == value.as_bytes())
                && values.next().is_none()
        };
        // Direct clients use native TLS. Only the local reverse proxy may upgrade.
        if !peer.is_loopback()
            || request.uri() != PATH
            || !matches("origin", &self.value)
            || !matches("host", &self.authority)
            || !matches("sec-websocket-protocol", PROTOCOL)
        {
            return None;
        }
        // The proxy overwrites this header to preserve the original rate-limit key.
        if headers.contains_key("x-real-ip") {
            let mut values = headers.get_all("x-real-ip").iter();
            let remote = values.next()?.to_str().ok()?.parse().ok()?;
            return values.next().is_none().then_some(remote);
        }
        Some(peer)
    }
}

type Reader<S> = SplitStream<WebSocketStream<S>>;
type Writer<S> = SplitSink<WebSocketStream<S>, Message>;

fn invalid_data(_: tokio_tungstenite::tungstenite::Error) -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub(super) async fn accept<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    peer: IpAddr,
    origin: Origin,
) -> io::Result<(Reader<S>, Writer<S>, IpAddr)> {
    let config = WebSocketConfig::default()
        .read_buffer_size(8192)
        .write_buffer_size(0)
        .max_write_buffer_size(MAX_FRAME_BYTES + 1024)
        .max_frame_size(Some(MAX_FRAME_BYTES))
        .max_message_size(Some(MAX_FRAME_BYTES));
    let mut remote = peer;
    #[allow(clippy::result_large_err)]
    let handshake = |request: &Request, mut response: Response| {
        let Some(address) = origin.peer(request, peer) else {
            let mut rejected = ErrorResponse::new(None);
            *rejected.status_mut() = StatusCode::FORBIDDEN;
            return Err(rejected);
        };
        remote = address;
        response
            .headers_mut()
            .insert("sec-websocket-protocol", HeaderValue::from_static(PROTOCOL));
        Ok(response)
    };
    let socket = accept_hdr_async_with_config(stream, handshake, Some(config))
        .await
        .map_err(invalid_data)?;
    let (writer, reader) = socket.split();
    Ok((reader, writer, remote))
}

impl<S: AsyncRead + AsyncWrite + Unpin> FrameReader for Reader<S> {
    async fn read_rl(&mut self, layer: u32) -> io::Result<Option<Frame>> {
        while let Some(message) = self.next().await {
            match message.map_err(invalid_data)? {
                Message::Binary(bytes) => {
                    let frame = codec::decode_body_at(&bytes, layer)?;
                    if let rl::FramePacket::InvokeWithLayer(hello) = &frame.packet {
                        if hello
                            .query
                            .device
                            .as_ref()
                            .is_none_or(|device| device.platform() != rl::Platform::Web)
                        {
                            return Err(io::ErrorKind::PermissionDenied.into());
                        }
                    }
                    return Ok(Some(frame));
                }
                // Tungstenite flushes pending pongs on its next read. Control traffic never renews the RPC deadline.
                Message::Ping(_) | Message::Pong(_) => tokio::task::consume_budget().await,
                Message::Close(_) => break,
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        Ok(None)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> FrameWriter for Writer<S> {
    async fn write_rl(&mut self, frame: &Frame, layer: u32) -> io::Result<()> {
        let bytes = Bytes::from(codec::encode_at(frame, layer)?);
        self.send(Message::Binary(bytes.slice(codec::PREFIX_BYTES..)))
            .await
            .map_err(invalid_data)
    }
}

pub(super) async fn close<S: AsyncRead + AsyncWrite + Unpin>(writer: &mut Writer<S>) {
    let _ = timeout(Duration::from_secs(2), writer.close()).await;
}
