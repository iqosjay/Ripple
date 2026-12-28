use std::io::ErrorKind;

use ripple_wire::{
    read_frame,
    rl::{self, frame::Packet, response},
    write_frame, MAX_FRAME_BYTES,
};
use rl_runtime::Wire;
use tokio::io::{duplex, BufWriter};

const PING: &[u8] = &[
    0, 0, 0, 20, 96, 117, 198, 153, 1, 0, 0, 0, 0, 0, 0, 0, 135, 92, 126, 48, 5, 112, 227, 228,
];

fn ping() -> rl::Frame {
    rl::Frame {
        request_id: 1,
        packet: Packet::Ping(rl::Ping {}),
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
async fn a_non_aligned_frame_leaves_the_next_prefix_intact() {
    let frame = rl::Frame {
        request_id: 2,
        packet: Packet::Request(rl::Request::GetUpdates(rl::GetUpdatesRequest {
            after_seq: 0,
            limit: 64,
        })),
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &frame).await.unwrap();
    assert_eq!(bytes.len(), 33);
    bytes.extend_from_slice(PING);
    let mut reader = bytes.as_slice();
    assert_eq!(read_frame(&mut reader).await.unwrap(), Some(frame));
    assert_eq!(read_frame(&mut reader).await.unwrap(), Some(ping()));
    assert!(reader.is_empty());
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
async fn unknown_constructor_is_rejected_before_dispatch() {
    let mut wire = PING.to_vec();
    wire[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_frame(&mut wire.as_slice()).await.is_err());
}

#[tokio::test]
async fn events_cannot_claim_a_request_id() {
    let mut event = rl::Frame {
        request_id: 0,
        packet: Packet::Event(rl::Event::Revoked(rl::SessionRevoked::default())),
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &event).await.unwrap();
    let valid = bytes.clone();
    event.request_id = 1;
    assert_eq!(
        write_frame(&mut bytes, &event).await.unwrap_err().kind(),
        ErrorKind::InvalidData
    );
    assert_eq!(bytes, valid);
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
async fn rejects_an_invalid_id_before_dispatch_or_write() {
    let frame = rl::Frame {
        request_id: 0,
        packet: Packet::Request(rl::Request::Logout(rl::LogoutRequest {})),
    };
    let mut bytes = Vec::new();
    assert!(write_frame(&mut bytes, &frame).await.is_err());
    assert!(bytes.is_empty());
    let wire = frame.encode_to_vec().unwrap();
    bytes.extend_from_slice(&(wire.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&wire);
    assert!(read_frame(&mut bytes.as_slice()).await.is_err());
}

#[tokio::test]
async fn unknown_method_can_receive_a_typed_error() {
    let mut bytes = Vec::new();
    let frame = rl::Frame {
        request_id: 8,
        packet: Packet::Response(response::Payload::Error(rl::Error {
            code: rl::ErrorCode::UnsupportedMethod as i32,
            ..Default::default()
        })),
    };
    write_frame(&mut bytes, &frame).await.unwrap();
    assert_eq!(
        read_frame(&mut bytes.as_slice()).await.unwrap(),
        Some(frame)
    );
}
