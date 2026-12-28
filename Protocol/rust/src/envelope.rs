use crate::rl::{frame::Packet, Frame, Response};
use std::io;

pub(crate) fn validate(frame: &Frame) -> io::Result<()> {
    let valid = match &frame.packet {
        Packet::Event(_) => frame.request_id == 0,
        Packet::Response(Response::Error(e)) => frame.request_id != 0 && e.code > 0,
        _ => frame.request_id != 0,
    };
    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inconsistent RPC envelope",
        ))
    }
}
