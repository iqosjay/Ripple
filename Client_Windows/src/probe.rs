use std::{
    io,
    time::{Duration, Instant},
};

use ripple_wire::{pb, read_frame, write_frame, MAX_FRAME_BYTES, VERSION};
use tokio::io::{AsyncRead, AsyncWrite};
use uuid::Uuid;

pub struct Report {
    pub hello: pb::HelloResponse,
    pub round_trip: Duration,
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub(crate) async fn expect_reply<S: AsyncRead + Unpin>(
    stream: &mut S,
    request_id: u64,
    method: pb::Method,
) -> io::Result<pb::frame::Packet> {
    let reply = read_frame(stream).await?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "server closed before replying",
        )
    })?;
    if reply.version != VERSION || reply.request_id != request_id || reply.method != method as i32 {
        return Err(invalid("unexpected reply version, request ID or method"));
    }
    reply.packet.ok_or_else(|| invalid("missing reply"))
}

pub async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S) -> io::Result<Report> {
    use pb::frame::Packet;
    use pb::response::Payload;

    // All CLI commands use a new ephemeral device ID for each process.
    let hello = pb::HelloRequest {
        supported_versions: vec![VERSION],
        device: Some(pb::Device {
            device_id: Uuid::new_v4().as_bytes().to_vec(),
            platform: pb::Platform::WindowsCli as i32,
        }),
        // Opt into interleaved demo SyncEvents only on clients equipped to consume them.
        client_version: "0.1.1".into(),
        supports_message_events: true,
    };
    let request = pb::Frame {
        version: VERSION,
        request_id: 1,
        r#type: pb::PacketType::Request as i32,
        method: pb::Method::Hello as i32,
        packet: Some(Packet::Request(pb::Request {
            payload: Some(pb::request::Payload::Hello(hello)),
        })),
    };
    write_frame(stream, &request).await?;
    let Packet::Response(response) = expect_reply(stream, 1, pb::Method::Hello).await? else {
        return Err(invalid("expected Hello response"));
    };
    let hello = match response.payload {
        Some(Payload::Hello(hello)) => hello,
        Some(Payload::Error(error)) => {
            return Err(io::Error::other(format!(
                "server rejected Hello (code {})",
                error.code
            )));
        }
        _ => return Err(invalid("unexpected Hello payload")),
    };
    if hello.selected_version != VERSION
        || hello.server_time <= 0
        || !(1..=MAX_FRAME_BYTES).contains(&(hello.max_frame_bytes as usize))
        || hello.heartbeat_interval_ms == 0
    {
        return Err(invalid("invalid Hello parameters"));
    }

    let round_trip = ping(stream, 2).await?;
    Ok(Report { hello, round_trip })
}

pub(crate) async fn ping<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    request_id: u64,
) -> io::Result<Duration> {
    use pb::frame::Packet;

    let ping = pb::Frame {
        version: VERSION,
        request_id,
        r#type: pb::PacketType::Ping as i32,
        method: 0,
        packet: Some(Packet::Ping(pb::Ping {})),
    };
    let started = Instant::now();
    write_frame(stream, &ping).await?;
    let Packet::Pong(pong) = expect_reply(stream, request_id, pb::Method::Unspecified).await?
    else {
        return Err(invalid("expected Pong response"));
    };
    if pong.server_time <= 0 {
        return Err(invalid("missing server time"));
    }
    Ok(started.elapsed())
}

#[cfg(test)]
mod tests;
