use std::{
    collections::HashSet,
    io,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::demo;
use ripple_wire::{
    pb::{
        self, frame::Packet, request::Payload as Request, response::Payload as Response, ErrorCode,
        PacketType,
    },
    MAX_FRAME_BYTES, VERSION,
};

const HEARTBEAT_MS: u32 = 30_000;
const MAX_REQUEST_IDS: usize = 65_536;

#[derive(Default)]
pub(crate) struct Connection {
    demo: Option<demo::Client>,
    negotiated: bool,
    // Out-of-order request IDs are legal. Rotate the connection before this set grows unbounded.
    seen: HashSet<u64>,
}

pub(crate) struct Reply {
    pub(crate) frame: pb::Frame,
    pub(crate) close: bool,
}

impl Connection {
    pub(crate) fn new(demo: Option<demo::Server>) -> Self {
        Self {
            demo: demo.map(demo::Client::new),
            ..Self::default()
        }
    }

    pub(crate) async fn next_event(&mut self) -> io::Result<pb::Frame> {
        let Some(demo) = &mut self.demo else {
            return std::future::pending().await;
        };
        let sync = demo.next_event().await?;
        Ok(pb::Frame {
            version: VERSION,
            r#type: PacketType::Event as i32,
            packet: Some(Packet::Event(pb::Event {
                payload: Some(pb::event::Payload::Sync(sync)),
            })),
            ..Default::default()
        })
    }

    pub(crate) fn dispatch(&mut self, input: pb::Frame) -> io::Result<Reply> {
        let request_id = input.request_id;
        let fresh = request_id != 0 && self.seen.insert(request_id);
        let mut close = self.seen.len() >= MAX_REQUEST_IDS;
        let frame = match input.packet {
            Some(Packet::Request(request)) => {
                // The shared decoder has already matched method, packet type and payload tag.
                let payload = match self.request(input.version, fresh, request) {
                    Ok(payload) => payload,
                    Err(code) => {
                        close |= !self.negotiated
                            || matches!(
                                code,
                                ErrorCode::Protocol
                                    | ErrorCode::UnsupportedVersion
                                    | ErrorCode::SessionReplaced
                            );
                        Response::Error(pb::Error {
                            code: code as i32,
                            ..Default::default()
                        })
                    }
                };
                pb::Frame {
                    version: VERSION,
                    request_id,
                    r#type: PacketType::Response as i32,
                    method: input.method,
                    packet: Some(Packet::Response(pb::Response {
                        payload: Some(payload),
                    })),
                }
            }
            Some(Packet::Ping(_)) if self.negotiated && input.version == VERSION && fresh => {
                pb::Frame {
                    version: VERSION,
                    request_id,
                    r#type: PacketType::Pong as i32,
                    method: 0,
                    packet: Some(Packet::Pong(pb::Pong {
                        server_time: unix_millis(),
                    })),
                }
            }
            // Server-only packets and invalid heartbeats have no RPC response envelope.
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(Reply { frame, close })
    }

    fn request(
        &mut self,
        version: u32,
        fresh: bool,
        request: pb::Request,
    ) -> Result<Response, ErrorCode> {
        if !fresh {
            return Err(ErrorCode::Protocol);
        }
        if version != VERSION {
            return Err(ErrorCode::UnsupportedVersion);
        }
        match (self.negotiated, request.payload) {
            (false, Some(Request::Hello(hello))) => {
                validate_hello(&hello)?;
                if let (Some(demo), Some(device)) = (&mut self.demo, hello.device) {
                    demo.device = device;
                    // Older demo clients expect only a matching reply on each read.
                    demo.push_enabled = hello.client_version == "0.1.1";
                }
                self.negotiated = true;
                Ok(Response::Hello(pb::HelloResponse {
                    selected_version: VERSION,
                    server_time: unix_millis(),
                    max_frame_bytes: MAX_FRAME_BYTES as u32,
                    heartbeat_interval_ms: HEARTBEAT_MS,
                }))
            }
            (false, _) | (true, Some(Request::Hello(_))) => Err(ErrorCode::Protocol),
            (true, Some(payload)) => self
                .demo
                .as_mut()
                .ok_or(ErrorCode::UnsupportedMethod)?
                .request(payload),
            (true, None) => Err(ErrorCode::UnsupportedMethod),
        }
    }
}

fn validate_hello(hello: &pb::HelloRequest) -> Result<(), ErrorCode> {
    if !hello.supported_versions.contains(&VERSION) {
        return Err(ErrorCode::UnsupportedVersion);
    }
    let device = hello.device.as_ref().ok_or(ErrorCode::InvalidArgument)?;
    let id = &device.device_id;
    if !matches!(
        device.platform(),
        pb::Platform::Android | pb::Platform::WindowsCli
    ) || id.len() != 16
        || id[6] >> 4 != 4
        || id[8] >> 6 != 2
        || hello.client_version.trim().is_empty()
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

pub(crate) fn unix_millis() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests;
