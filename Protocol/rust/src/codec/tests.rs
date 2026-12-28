use super::*;
use crate::rl::{self, frame::Packet, request};

#[test]
fn pong_uses_little_endian_rl_inside_a_big_endian_prefix() {
    let pong = Frame {
        request_id: 150,
        packet: Packet::Pong(rl::Pong { server_time: 300 }),
    };
    let bytes = [
        0, 0, 0, 28, 96, 117, 198, 153, 150, 0, 0, 0, 0, 0, 0, 0, 15, 177, 187, 229, 3, 215, 77,
        244, 44, 1, 0, 0, 0, 0, 0, 0,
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
    let payload = request::Payload::UploadChunk(rl::UploadChunkRequest {
        data: vec![0; data_len],
        ..Default::default()
    });
    Frame {
        request_id: 1,
        packet: Packet::Request(payload),
    }
}

#[test]
fn outbound_limit_counts_the_entire_body_but_excludes_the_prefix() {
    let overhead = chunk(0).encode_to_vec().unwrap().len();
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
