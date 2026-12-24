use crate::service::email_auth::EmailAuth;
use std::{io, net::IpAddr, sync::Arc};

use ripple_wire::{
    pb::{self, frame::Packet, response::Payload as Response, PacketType},
    VERSION,
};

use crate::{network::heartbeat, service::Services};

mod dispatcher;
mod middleware;
mod request_context;
#[cfg(test)]
mod tests;

pub(crate) use request_context::RequestContext;

#[derive(Clone, Default)]
pub(crate) struct Gateway {
    services: Option<Services>,
    email: Option<Arc<EmailAuth>>,
    peer: Option<IpAddr>,
}

pub(crate) struct Reply {
    pub(crate) frame: pb::Frame,
    pub(crate) close: bool,
}

impl Gateway {
    pub(crate) fn new(services: Option<Services>) -> Self {
        Self {
            services,
            ..Self::default()
        }
    }

    pub(crate) fn email() -> io::Result<Self> {
        Ok(Self {
            email: Some(EmailAuth::load()?),
            ..Self::default()
        })
    }

    pub(crate) fn for_peer(mut self, peer: IpAddr) -> Self {
        self.peer = Some(peer);
        self
    }

    pub(crate) async fn handle(
        &self,
        mut context: RequestContext,
        input: pb::Frame,
    ) -> io::Result<(RequestContext, Reply)> {
        if (self.email.is_some() || self.services.as_ref().is_some_and(Services::persistent))
            && matches!(input.packet, Some(Packet::Request(_)))
        {
            let gateway = self.clone();
            return crate::repository::database::run(move || {
                let reply = gateway.dispatch(&mut context, input)?;
                Ok((context, reply))
            })
            .await;
        }
        let reply = self.dispatch(&mut context, input)?;
        Ok((context, reply))
    }

    pub(crate) fn dispatch(
        &self,
        context: &mut RequestContext,
        input: pb::Frame,
    ) -> io::Result<Reply> {
        // The shared decoder already matched packet type, method and payload tag.
        let checked = middleware::check_envelope(context, &input);
        let mut close = context.request_limit_reached();
        let frame = match input.packet {
            Some(Packet::Request(request)) => {
                let result = checked.and_then(|()| dispatcher::request(self, context, request));
                let payload = match result {
                    Ok(payload) => payload,
                    Err(code) => {
                        close |= middleware::close_after_error(context, code);
                        Response::Error(pb::Error {
                            code: code as i32,
                            ..Default::default()
                        })
                    }
                };
                pb::Frame {
                    version: VERSION,
                    request_id: input.request_id,
                    r#type: PacketType::Response as i32,
                    method: input.method,
                    packet: Some(Packet::Response(pb::Response {
                        payload: Some(payload),
                    })),
                }
            }
            Some(Packet::Ping(_)) if context.negotiated && checked.is_ok() => {
                heartbeat::pong(input.request_id)
            }
            // Server-only packets and invalid heartbeats have no RPC response envelope.
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(Reply { frame, close })
    }
}
