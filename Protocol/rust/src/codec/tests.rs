use super::*;
use crate::{
    pb::{self, frame::Packet, request, Method, PacketType},
    VERSION,
};

#[test]
fn pong_uses_protobuf_varints_inside_a_fixed_width_prefix() {
    let pong = Frame {
        version: VERSION,
        request_id: 150,
        r#type: PacketType::Pong as i32,
        method: 0,
        packet: Some(Packet::Pong(pb::Pong { server_time: 300 })),
    };
    let bytes = [
        0, 0, 0, 12, 0x08, 1, 0x10, 0x96, 1, 0x18, 5, 0x72, 3, 0x08, 0xac, 2,
    ];
    assert_eq!(encode(&pong).unwrap(), bytes);
    assert_eq!(decode_body(&bytes[PREFIX_BYTES..]).unwrap(), pong);
}

#[test]
fn inbound_lengths_are_bounded_before_reading_the_body() {
    assert_eq!(decode_length([0, 0, 0, 1]).unwrap(), 1);
    assert_eq!(decode_length([0, 0x10, 0, 0]).unwrap(), MAX_FRAME_BYTES);
    for prefix in [[0; 4], [0, 0x10, 0, 1], [0xff; 4]] {
        assert_eq!(
            decode_length(prefix).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

fn chunk(data_len: usize) -> Frame {
    let payload = request::Payload::UploadChunk(pb::UploadChunkRequest {
        data: vec![0; data_len],
        ..Default::default()
    });
    Frame {
        version: VERSION,
        request_id: 1,
        r#type: PacketType::Request as i32,
        method: Method::UploadChunk as i32,
        packet: Some(Packet::Request(pb::Request {
            payload: Some(payload),
        })),
    }
}

#[test]
fn outbound_limit_counts_the_entire_body_but_excludes_the_prefix() {
    // The nested length varints keep the same width on both sides of this boundary.
    let overhead = chunk(MAX_FRAME_BYTES).encoded_len() - MAX_FRAME_BYTES;
    let capacity = MAX_FRAME_BYTES - overhead;
    let body = chunk(capacity);
    let bytes = encode(&body).unwrap();
    assert_eq!(bytes.len(), MAX_FRAME_BYTES + PREFIX_BYTES);
    assert_eq!(&bytes[..PREFIX_BYTES], &[0, 0x10, 0, 0]);
    assert_eq!(decode_body(&bytes[PREFIX_BYTES..]).unwrap(), body);
    assert_eq!(
        encode(&chunk(capacity + 1)).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}
