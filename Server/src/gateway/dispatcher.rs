use ripple_wire::{
    pb::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
    MAX_FRAME_BYTES, VERSION,
};

use super::{middleware, RequestContext};
use crate::{common::clock::unix_millis, network::heartbeat, service::email_auth::EmailClient};

pub(super) fn request(
    gateway: &super::Gateway,
    context: &mut RequestContext,
    request: pb::Request,
) -> Result<Response, ErrorCode> {
    match (context.negotiated, request.payload) {
        (false, Some(Request::Hello(hello))) => {
            let device = middleware::validate_hello(hello)?;
            if let Some(mail) = &gateway.email {
                context.email = Some(EmailClient::new(
                    mail.clone(),
                    device,
                    gateway.peer.ok_or(ErrorCode::Internal)?,
                ));
            }
            context.negotiated = true;
            Ok(Response::Hello(pb::HelloResponse {
                selected_version: VERSION,
                server_time: unix_millis(),
                max_frame_bytes: MAX_FRAME_BYTES as u32,
                heartbeat_interval_ms: heartbeat::INTERVAL_MS,
                supports_message_events: false,
                supports_profiles: gateway.email.is_some(),
                supports_group_profiles: gateway.email.is_some(),
            }))
        }
        (false, _) | (true, Some(Request::Hello(_))) => Err(ErrorCode::Protocol),
        (true, Some(payload)) => match context.email.as_mut() {
            Some(client) => client.request(payload),
            None => Err(ErrorCode::UnsupportedMethod),
        },
        (true, None) => Err(ErrorCode::UnsupportedMethod),
    }
}
