use std::io::ErrorKind;

use prost::Message;
use ripple_wire::{
    pb::{self, frame::Packet, request, response, Method, PacketType},
    read_frame, write_frame, MAX_FRAME_BYTES, VERSION,
};
use tokio::io::{duplex, BufWriter};

const PING: &[u8] = &[0, 0, 0, 8, 8, 1, 16, 1, 24, 4, 106, 0];

fn ping() -> pb::Frame {
    pb::Frame {
        version: VERSION,
        request_id: 1,
        r#type: PacketType::Ping as i32,
        method: 0,
        packet: Some(Packet::Ping(pb::Ping {})),
    }
}

#[tokio::test]
async fn matches_the_published_ping() {
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &ping()).await.unwrap();
    assert_eq!(bytes, PING);
    let mut source = bytes.as_slice();
    assert_eq!(read_frame(&mut source).await.unwrap(), Some(ping()));
    assert_eq!(read_frame(&mut source).await.unwrap(), None);
}

#[tokio::test]
async fn one_byte_buffer_splits_both_header_and_body() {
    let (mut sender, mut receiver) = duplex(1);
    let writer = tokio::spawn(async move {
        write_frame(&mut sender, &ping()).await.unwrap();
        // Dropping a BufWriter discards any bytes the frame writer forgot to flush.
        let mut writer = BufWriter::new(sender);
        write_frame(&mut writer, &ping()).await.unwrap();
    });
    for _ in 0..2 {
        assert_eq!(read_frame(&mut receiver).await.unwrap(), Some(ping()));
    }
    writer.await.unwrap();
    assert_eq!(read_frame(&mut receiver).await.unwrap(), None);
}

#[tokio::test]
async fn unknown_request_payload_keeps_the_method_for_error_dispatch() {
    // A v1 reader skips the nested oneof field numbered 134. The outer method still identifies it.
    let mut source: &[u8] = &[
        0, 0, 0, 14, 0x08, 1, 0x10, 8, 0x18, 1, 0x20, 0x86, 1, 0x52, 3, 0xb2, 8, 0,
    ];
    let frame = read_frame(&mut source).await.unwrap().unwrap();
    assert_eq!(frame.request_id, 8);
    assert_eq!(frame.method, 134);
    assert_eq!(
        frame.packet,
        Some(Packet::Request(pb::Request { payload: None }))
    );
    assert!(source.is_empty());
}

#[tokio::test]
async fn events_cannot_claim_a_request_id_or_rpc_method() {
    let mut event = pb::Frame {
        version: VERSION,
        request_id: 0,
        r#type: PacketType::Event as i32,
        method: 0,
        packet: Some(Packet::Event(pb::Event {
            payload: Some(pb::event::Payload::Revoked(pb::SessionRevoked::default())),
        })),
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &event).await.unwrap();
    let valid = bytes.clone();
    for (request_id, method) in [(1, 0), (0, Method::Logout as i32)] {
        event.request_id = request_id;
        event.method = method;
        let error = write_frame(&mut bytes, &event).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert_eq!(bytes, valid);
    }
}

#[tokio::test]
async fn rejects_truncation_length_abuse_and_invalid_payloads() {
    for size in 1..PING.len() {
        let mut truncated = &PING[..size];
        assert_eq!(
            read_frame(&mut truncated).await.unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
    }
    for size in [0, MAX_FRAME_BYTES as u32 + 1, u32::MAX] {
        let bytes = size.to_be_bytes();
        let error = read_frame(&mut &bytes[..]).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }
    let mut broken = &[0u8, 0, 0, 1, 0xff][..];
    assert_eq!(
        read_frame(&mut broken).await.unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[tokio::test]
async fn mismatched_rpc_is_invalid_before_dispatch_or_write() {
    let frame = pb::Frame {
        version: VERSION,
        request_id: 7,
        r#type: PacketType::Request as i32,
        method: Method::Hello as i32,
        packet: Some(Packet::Request(pb::Request {
            payload: Some(request::Payload::Logout(pb::LogoutRequest {})),
        })),
    };
    let mut bytes = Vec::new();
    assert!(write_frame(&mut bytes, &frame).await.is_err());
    assert!(bytes.is_empty());
    bytes.extend_from_slice(&(frame.encoded_len() as u32).to_be_bytes());
    frame.encode(&mut bytes).unwrap();
    assert!(read_frame(&mut bytes.as_slice()).await.is_err());
}

#[tokio::test]
async fn unknown_method_can_receive_a_typed_error() {
    let mut bytes = Vec::new();
    let frame = pb::Frame {
        version: VERSION,
        request_id: 8,
        r#type: PacketType::Response as i32,
        method: 134,
        packet: Some(Packet::Response(pb::Response {
            payload: Some(response::Payload::Error(pb::Error {
                code: pb::ErrorCode::UnsupportedMethod as i32,
                ..Default::default()
            })),
        })),
    };
    write_frame(&mut bytes, &frame).await.unwrap();
    assert_eq!(
        read_frame(&mut bytes.as_slice()).await.unwrap(),
        Some(frame)
    );
}
