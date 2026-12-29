use std::{collections::HashSet, io};

use ripple_wire::rl::{self, frame::Packet};

const MAX_REQUEST_IDS: usize = 65_536;

/// State shared by requests and pushes on one negotiated transport.
#[derive(Default)]
pub(crate) struct RequestContext {
    pub(super) email: Option<crate::service::email_auth::EmailClient>,
    pub(super) layer: Option<u32>,
    // IDs may arrive out of order. Rotate the connection before this set grows unbounded.
    seen: HashSet<u64>,
}

impl RequestContext {
    pub(crate) fn write_permit(
        &self,
        packet: &rl::FramePacket,
    ) -> io::Result<Option<crate::service::email_auth::WritePermit>> {
        match &self.email {
            Some(client) => client.write_permit(packet),
            None => Ok(None),
        }
    }

    pub(crate) fn layer(&self) -> u32 {
        self.layer.unwrap_or(super::middleware::ENABLED_MAX_LAYER)
    }

    pub(super) fn register(&mut self, request_id: u64) -> bool {
        request_id != 0 && self.seen.insert(request_id)
    }

    pub(super) fn request_limit_reached(&self) -> bool {
        self.seen.len() >= MAX_REQUEST_IDS
    }

    pub(crate) async fn next_event(&mut self) -> io::Result<rl::Frame> {
        let payload = if let Some(client) = &self.email {
            client.next_event().await?
        } else {
            return std::future::pending().await;
        };
        Ok(rl::Frame {
            packet: Packet::Event(payload),
            ..Default::default()
        })
    }
}
