use ripple_wire::{
    rl::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
    MAX_FRAME_BYTES,
};

use super::{middleware, RequestContext};
use crate::{common::clock::unix_millis, network::heartbeat, service::email_auth::EmailClient};

pub(super) fn request(
    gateway: &super::Gateway,
    context: &mut RequestContext,
    packet: rl::FramePacket,
) -> Result<Response, ErrorCode> {
    match (context.layer, packet) {
        (
            None,
            rl::FramePacket::InvokeWithLayer(rl::RlInvokeWithLayer {
                layer,
                query: hello,
            }),
        ) => {
            let device = middleware::validate_hello(layer, hello)?;
            if let Some(mail) = &gateway.email {
                context.email = Some(EmailClient::new(
                    mail.clone(),
                    device,
                    gateway.peer.ok_or(ErrorCode::Internal)?,
                    layer,
                ));
            }
            context.layer = Some(layer);
            Ok(Response::Hello(rl::HelloResponse {
                layer,
                server_time: unix_millis(),
                max_frame_bytes: MAX_FRAME_BYTES as u32,
                heartbeat_interval_ms: heartbeat::INTERVAL_MS,
                supports_message_events: false,
                supports_profiles: gateway.email.is_some(),
                supports_group_profiles: gateway.email.is_some(),
            }))
        }
        (_, rl::FramePacket::Request(Request::Hello(_))) => Err(ErrorCode::Protocol),
        (Some(_), rl::FramePacket::Request(payload)) => match context.email.as_mut() {
            Some(client) => client.request(payload),
            None => Err(ErrorCode::UnsupportedMethod),
        },
        _ => Err(ErrorCode::Protocol),
    }
}
