use std::time::Duration;

use subtle::ConstantTimeEq;
use uuid::Uuid;

use super::{pb, unix_millis, valid_id, ErrorCode, Request, State, USERS};

const TOKEN_BYTES: usize = 32;
const ACCESS_TTL: Duration = Duration::from_secs(15 * 60);
const REFRESH_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);

pub(super) struct Session {
    device: pb::Device,
    pub(super) current: pb::Session,
    // Only the immediate predecessor can recover a lost refresh response.
    previous_refresh: Option<pb::RefreshSessionRequest>,
}

fn new_token() -> Result<Vec<u8>, ErrorCode> {
    let mut token = vec![0; TOKEN_BYTES];
    getrandom::fill(&mut token).map_err(|_| ErrorCode::Internal)?;
    Ok(token)
}

impl Session {
    pub(super) fn new(device: pb::Device, index: usize) -> Result<Self, ErrorCode> {
        let user = USERS[index];
        let mut session = Self {
            device,
            current: pb::Session {
                session_id: Uuid::new_v4().as_bytes().to_vec(),
                account: Some(pb::Account {
                    email: user.email.into(),
                    profile: Some(pb::User {
                        user_id: user.id,
                        nickname: user.name.into(),
                        revision: 1,
                        ..Default::default()
                    }),
                }),
                ..Default::default()
            },
            previous_refresh: None,
        };
        if session.device.platform() == pb::Platform::Android {
            session.rotate()?;
        }
        Ok(session)
    }

    fn rotate(&mut self) -> Result<(), ErrorCode> {
        // Generate both before mutating state so an entropy failure leaves a valid retry.
        let access = new_token()?;
        let refresh = new_token()?;
        let now = unix_millis();
        self.current.access_token = access;
        self.current.refresh_token = refresh;
        self.current.access_expires_at = now + ACCESS_TTL.as_millis() as i64;
        self.current.refresh_expires_at = now + REFRESH_TTL.as_millis() as i64;
        Ok(())
    }

    pub(super) fn access_expired(&self) -> bool {
        self.device.platform() == pb::Platform::Android
            && self.current.access_expires_at <= unix_millis()
    }

    fn refresh(&mut self, input: &pb::RefreshSessionRequest) -> Result<(), ErrorCode> {
        if self.current.refresh_expires_at <= unix_millis() {
            return Err(ErrorCode::Unauthenticated);
        }
        let current = bool::from(self.current.refresh_token.ct_eq(&input.refresh_token));
        if let Some(previous) = &self.previous_refresh {
            if previous.operation_id == input.operation_id {
                if bool::from(previous.refresh_token.ct_eq(&input.refresh_token)) {
                    return Ok(());
                }
                if current {
                    return Err(ErrorCode::IdempotencyMismatch);
                }
            }
        }
        if !current {
            return Err(ErrorCode::Unauthenticated);
        }
        self.rotate()?;
        self.previous_refresh = Some(input.clone());
        Ok(())
    }
}

impl State {
    pub(super) fn recover(
        &mut self,
        device: &pb::Device,
        account: Option<usize>,
        request: &Request,
    ) -> Result<(usize, &pb::Session), ErrorCode> {
        if let Request::RefreshSession(input) = request {
            if !valid_id(&input.operation_id) {
                return Err(ErrorCode::InvalidArgument);
            }
        }
        // A connection that is already authenticated cannot switch accounts implicitly.
        for (&(index, _), session) in &mut self.sessions {
            if session.device != *device || account.is_some_and(|active| active != index) {
                continue;
            }
            match request {
                Request::ResumeSession(input) => {
                    if session.access_expired()
                        || !bool::from(session.current.access_token.ct_eq(&input.access_token))
                    {
                        continue;
                    }
                }
                Request::RefreshSession(input) => match session.refresh(input) {
                    Ok(()) => {}
                    Err(ErrorCode::Unauthenticated) => continue,
                    Err(error) => return Err(error),
                },
                _ => return Err(ErrorCode::UnsupportedMethod),
            }
            return Ok((index, &session.current));
        }
        Err(ErrorCode::Unauthenticated)
    }
}
