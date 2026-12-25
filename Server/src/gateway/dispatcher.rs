use ripple_wire::{
    pb::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
    MAX_FRAME_BYTES, VERSION,
};

use super::{middleware, RequestContext};
use crate::{
    common::clock::unix_millis,
    network::heartbeat,
    service::{email_auth::EmailClient, Client},
};

pub(super) fn request(
    gateway: &super::Gateway,
    context: &mut RequestContext,
    request: pb::Request,
) -> Result<Response, ErrorCode> {
    match (context.negotiated, request.payload) {
        (false, Some(Request::Hello(hello))) => {
            // A legacy client equates message IDs with account positions. It cannot
            // safely advance across receipts or apply a deletion to its local cache.
            let supports_message_events = gateway.services.is_some();
            if supports_message_events && !hello.supports_message_events {
                return Err(ErrorCode::UnsupportedVersion);
            }
            let push_enabled = matches!(hello.client_version.as_str(), "0.1.1" | "0.1.2");
            let device = middleware::validate_hello(hello)?;
            if let Some(mail) = &gateway.email {
                context.email = Some(EmailClient::new(
                    mail.clone(),
                    device,
                    gateway.peer.ok_or(ErrorCode::Internal)?,
                ));
            } else if let Some(services) = &gateway.services {
                context.client = Some(Client::new(services.clone(), device, push_enabled));
            }
            context.negotiated = true;
            Ok(Response::Hello(pb::HelloResponse {
                selected_version: VERSION,
                server_time: unix_millis(),
                max_frame_bytes: MAX_FRAME_BYTES as u32,
                heartbeat_interval_ms: heartbeat::INTERVAL_MS,
                supports_message_events,
                supports_profiles: gateway.services.is_some(),
                supports_group_profiles: gateway.services.is_some() || gateway.email.is_some(),
            }))
        }
        (false, _) | (true, Some(Request::Hello(_))) => Err(ErrorCode::Protocol),
        (true, Some(payload)) => match context.email.as_mut() {
            Some(client) => client.request(payload),
            None => context
                .client
                .as_mut()
                .ok_or(ErrorCode::UnsupportedMethod)?
                .request(payload),
        },
        (true, None) => Err(ErrorCode::UnsupportedMethod),
    }
}
