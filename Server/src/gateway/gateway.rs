use crate::service::email_auth::EmailAuth;
use std::{io, net::IpAddr, sync::Arc};

use ripple_wire::rl::{self, frame::Packet, response::Payload as Response};

use crate::network::heartbeat;

mod dispatcher;
mod middleware;
mod request_context;
#[cfg(test)]
mod tests;

pub(crate) use request_context::RequestContext;

#[derive(Clone, Default)]
pub(crate) struct Gateway {
    email: Option<Arc<EmailAuth>>,
    peer: Option<IpAddr>,
}

pub(crate) struct Reply {
    pub(crate) frame: rl::Frame,
    pub(crate) close: bool,
}

impl Gateway {
    pub(crate) async fn deliver_call_records(&self) {
        match &self.email {
            Some(service) => service.deliver_call_records().await,
            None => std::future::pending().await,
        }
    }

    pub(crate) async fn deliver_bot(&self) {
        match &self.email {
            Some(service) => service.deliver_bot().await,
            None => std::future::pending().await,
        }
    }

    pub(crate) async fn deliver_messages(&self) {
        match &self.email {
            Some(service) => service.deliver_messages().await,
            None => std::future::pending().await,
        }
    }

    pub(crate) async fn deliver_profiles(&self) {
        match &self.email {
            Some(service) => service.deliver_profiles().await,
            None => std::future::pending().await,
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
        input: rl::Frame,
    ) -> io::Result<(RequestContext, Reply)> {
        if self.email.is_some()
            && matches!(
                input.packet,
                Packet::Request(_) | Packet::InvokeWithLayer(_)
            )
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
        input: rl::Frame,
    ) -> io::Result<Reply> {
        let checked = middleware::check_envelope(context, &input);
        let mut close = context.request_limit_reached();
        let frame = match input.packet {
            request @ (Packet::Request(_) | Packet::InvokeWithLayer(_)) => {
                let method = match &request {
                    Packet::Request(input) => ripple_wire::request_method(input),
                    _ => rl::Method::Hello,
                };
                let result = checked.and_then(|()| dispatcher::request(self, context, request));
                let payload = match result {
                    Ok(payload) => payload,
                    Err(code) => {
                        close |= middleware::close_after_error(context, code);
                        let retryable =
                            matches!(method, rl::Method::SendMessage | rl::Method::GetSendStatus)
                                && matches!(
                                    code,
                                    rl::ErrorCode::RateLimited | rl::ErrorCode::Unavailable
                                );
                        Response::Error(rl::Error {
                            code: code as i32,
                            retryable,
                            retry_after_ms: if retryable { 1000 } else { 0 },
                            ..Default::default()
                        })
                    }
                };
                if !method.accepts(&payload) {
                    return Err(io::Error::other("Unexpected RPC response"));
                }
                rl::Frame {
                    request_id: input.request_id,
                    packet: Packet::Response(payload),
                }
            }
            Packet::Ping(_) if context.layer.is_some() && checked.is_ok() => {
                heartbeat::pong(input.request_id)
            }
            // Server-only packets and invalid heartbeats have no RPC response envelope.
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        Ok(Reply { frame, close })
    }
}
