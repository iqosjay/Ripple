use std::{future::pending, io};

use ripple_wire::pb::{
    self, request::Payload as Request, response::Payload as Response, ErrorCode,
};

use super::{sync_service, Client, Services, Subscription};
use crate::{push, repository::database};

impl Client {
    pub(crate) fn new(services: Services, device: pb::Device, push_enabled: bool) -> Self {
        Self {
            services,
            device,
            challenge: None,
            identity: None,
            push_enabled,
            subscription: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn push_enabled(&self) -> bool {
        self.push_enabled
    }

    pub(crate) async fn next_event(&mut self) -> io::Result<pb::SyncEvent> {
        let (Some(identity), Some(sub)) = (&self.identity, &mut self.subscription) else {
            return pending().await;
        };
        let cursor = sub.wait().await;
        let services = self.services.clone();
        let persistent = services.persistent();
        let identity = identity.clone();
        let read = move || {
            let backend = &services.0;
            let sessions = backend
                .sessions
                .read()
                .map_err(|_| io::Error::other("Session lock failed"))?;
            let Ok(viewer) = sessions.authorize(&identity) else {
                return Ok(None);
            };
            backend
                .messages
                .get(viewer, cursor)
                .and_then(|message| push::event(message, &backend.chat, viewer, cursor))
                .map(Some)
                .map_err(|_| io::Error::other("Cannot load push event"))
        };
        let result = if persistent {
            database::run(read).await?
        } else {
            read()?
        };
        let Some(event) = result else {
            return pending().await;
        };
        // A competing incoming RPC may cancel the read. Only advance on actual delivery.
        sub.advance();
        Ok(event)
    }

    fn sign_in(&mut self, request: Request) -> Result<Response, ErrorCode> {
        let backend = &self.services.0;
        let mut sessions = backend.sessions.write().map_err(|_| ErrorCode::Internal)?;
        // Read the subscription boundary before mutating the session. A database error must
        // not rotate a token or replace a working login without a response.
        let cursor = if self.push_enabled && self.subscription.is_none() {
            Some(backend.messages.latest()?)
        } else {
            None
        };
        let (identity, session) = match &request {
            Request::Login(input) => {
                let account = backend.auth.verify(&mut self.challenge, input)?;
                sessions.login(self.device.clone(), account)?
            }
            Request::ResumeSession(_) | Request::RefreshSession(_) => {
                sessions.recover(&self.device, self.identity.as_ref(), &request)?
            }
            _ => return Err(ErrorCode::UnsupportedMethod),
        };
        self.challenge = None;
        // Register under the same write guard as the login. Keep an existing cursor on refresh.
        if let Some(cursor) = cursor {
            self.subscription = Some(Subscription::new(&mut sessions, &identity, cursor));
        }
        self.identity = Some(identity);
        match request {
            Request::Login(_) => Ok(Response::Login(pb::LoginResponse {
                registered: false,
                session: Some(session),
            })),
            Request::ResumeSession(_) => Ok(Response::ResumeSession(pb::ResumeSessionResponse {
                account: session.account,
                session_id: session.session_id,
            })),
            Request::RefreshSession(_) => {
                Ok(Response::RefreshSession(pb::RefreshSessionResponse {
                    session: Some(session),
                }))
            }
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }

    pub(crate) fn request(&mut self, request: Request) -> Result<Response, ErrorCode> {
        if matches!(
            request,
            Request::ResumeSession(_) | Request::RefreshSession(_)
        ) {
            return self.sign_in(request);
        }
        let backend = &self.services.0;
        let Some(identity) = self.identity.as_ref() else {
            return match request {
                Request::SendEmailCode(input) => backend.auth.issue(&mut self.challenge, input),
                Request::Login(_) => self.sign_in(request),
                Request::SendMessage(_)
                | Request::GetUpdates(_)
                | Request::BeginUpload(_)
                | Request::UploadChunk(_)
                | Request::GetUpload(_)
                | Request::FinishUpload(_)
                | Request::CancelUpload(_)
                | Request::DownloadChunk(_) => Err(ErrorCode::Unauthenticated),
                _ => Err(ErrorCode::UnsupportedMethod),
            };
        };

        if matches!(request, Request::Logout(_)) {
            backend
                .sessions
                .write()
                .map_err(|_| ErrorCode::Internal)?
                .logout(identity)?;
            self.identity = None;
            self.subscription = None;
            return Ok(Response::Logout(pb::LogoutResponse {}));
        }

        // A replacement or logout must not race an already authorized operation.
        let sessions = backend.sessions.read().map_err(|_| ErrorCode::Internal)?;
        let user_id = sessions.authorize(identity)?;
        match request {
            Request::SendMessage(input) => backend.send(&sessions, user_id, input),
            Request::GetUpdates(input) => {
                sync_service::updates(&backend.messages, &backend.chat, user_id, input)
            }
            Request::DownloadChunk(input) => {
                backend
                    .files
                    .download(&backend.messages, &backend.chat, user_id, input)
            }
            Request::BeginUpload(_)
            | Request::UploadChunk(_)
            | Request::GetUpload(_)
            | Request::FinishUpload(_)
            | Request::CancelUpload(_) => backend.files.upload(user_id, request),
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }
}
