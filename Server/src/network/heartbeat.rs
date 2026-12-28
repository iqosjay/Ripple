use std::time::Duration;

use ripple_wire::rl::{frame::Packet, Frame, Pong};

use crate::common::clock::unix_millis;

pub(crate) const INTERVAL_MS: u32 = 30_000;
pub(super) const IDLE_TIMEOUT: Duration = Duration::from_millis(3 * INTERVAL_MS as u64);

pub(crate) fn pong(request_id: u64) -> Frame {
    Frame {
        request_id,
        packet: Packet::Pong(Pong {
            server_time: unix_millis(),
        }),
    }
}
