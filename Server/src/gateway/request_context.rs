use std::{collections::HashSet, io};

use ripple_wire::{
    pb::{self, frame::Packet, PacketType},
    VERSION,
};

use crate::service::Client;

const MAX_REQUEST_IDS: usize = 65_536;

/// State shared by requests and pushes on one negotiated transport.
#[derive(Default)]
pub(crate) struct RequestContext {
    pub(super) client: Option<Client>,
    pub(super) email: Option<crate::service::email_auth::EmailClient>,
    pub(super) negotiated: bool,
    // IDs may arrive out of order. Rotate the connection before this set grows unbounded.
    seen: HashSet<u64>,
}

impl RequestContext {
    pub(super) fn register(&mut self, request_id: u64) -> bool {
        request_id != 0 && self.seen.insert(request_id)
    }

    pub(super) fn request_limit_reached(&self) -> bool {
        self.seen.len() >= MAX_REQUEST_IDS
    }

    pub(crate) async fn next_event(&mut self) -> io::Result<pb::Frame> {
        let payload = if let Some(client) = &mut self.client {
            client.next_payload().await?
        } else if let Some(client) = &self.email {
            client.next_group_event().await?;
            pb::event::Payload::GroupListChanged(pb::GroupListChanged {})
        } else {
            return std::future::pending().await;
        };
        Ok(pb::Frame {
            version: VERSION,
            r#type: PacketType::Event as i32,
            packet: Some(Packet::Event(pb::Event {
                payload: Some(payload),
            })),
            ..Default::default()
        })
    }
}
