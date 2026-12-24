use std::time::Duration;

use ripple_wire::{
    pb::{frame::Packet, Frame, PacketType, Pong},
    VERSION,
};

use crate::common::clock::unix_millis;

pub(crate) const INTERVAL_MS: u32 = 30_000;
pub(super) const IDLE_TIMEOUT: Duration = Duration::from_millis(3 * INTERVAL_MS as u64);

pub(crate) fn pong(request_id: u64) -> Frame {
    Frame {
        version: VERSION,
        request_id,
        r#type: PacketType::Pong as i32,
        method: 0,
        packet: Some(Packet::Pong(Pong {
            server_time: unix_millis(),
        })),
    }
}
