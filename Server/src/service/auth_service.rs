use ripple_wire::pb::{self, response::Payload as Response, ErrorCode};
use std::{
    io,
    time::{Duration, Instant},
};
use uuid::Uuid;

use super::rate_limiter::{RateLimiter, COOLDOWN};
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::user_repository::UserRepository,
};

pub(super) const CODE_TTL: Duration = Duration::from_secs(75);
pub(crate) type GenerateCode = fn() -> Result<String, ErrorCode>;
pub(crate) type DeliverCode = fn(&pb::Account, &str) -> io::Result<()>;

pub(super) struct Challenge {
    pub(super) user_id: i32,
    pub(super) id: Uuid,
    pub(super) code: String,
    pub(super) deadline: Instant,
    pub(super) attempts: u8,
}

pub(super) fn random_code() -> Result<String, ErrorCode> {
    loop {
        let value = getrandom::u32().map_err(|_| ErrorCode::Internal)? & 0x000f_ffff;
        if value < 1_000_000 {
            return Ok(format!("{value:06}"));
        }
    }
}

pub(super) struct AuthService {
    pub(super) users: UserRepository,
    pub(super) limiter: RateLimiter,
    pub(super) generate: GenerateCode,
    pub(super) deliver: DeliverCode,
}

impl AuthService {
    pub(super) fn issue(
        &self,
        pending: &mut Option<Challenge>,
        input: pb::SendEmailCodeRequest,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&input.operation_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let user_id = self.users.find(&input.email)?;
        let (id, code) = self
            .limiter
            .reserve(user_id, || Ok((Uuid::new_v4(), (self.generate)()?)))?;
        (self.deliver)(self.users.get(user_id)?, &code).map_err(|_| ErrorCode::Unavailable)?;
        *pending = Some(Challenge {
            user_id,
            id,
            code,
            deadline: Instant::now() + CODE_TTL,
            attempts: 3,
        });
        Ok(Response::SendEmailCode(pb::SendEmailCodeResponse {
            challenge_id: id.as_bytes().to_vec(),
            expires_at: unix_millis() + CODE_TTL.as_millis() as i64,
            resend_after_ms: COOLDOWN.as_millis() as u32,
        }))
    }

    pub(super) fn verify(
        &self,
        pending: &mut Option<Challenge>,
        input: &pb::LoginRequest,
    ) -> Result<pb::Account, ErrorCode> {
        if !valid_id(&input.operation_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut challenge = pending.take().ok_or(ErrorCode::InvalidCode)?;
        if challenge.deadline <= Instant::now()
            || challenge.id.as_bytes().as_slice() != input.challenge_id
        {
            return Err(ErrorCode::InvalidCode);
        }
        if input.code != challenge.code {
            challenge.attempts -= 1;
            if challenge.attempts > 0 {
                *pending = Some(challenge);
            }
            return Err(ErrorCode::InvalidCode);
        }

        self.users.get(challenge.user_id).cloned()
    }
}
