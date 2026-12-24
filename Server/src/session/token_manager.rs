use std::time::Duration;

use ripple_wire::pb::{self, ErrorCode};
use subtle::ConstantTimeEq;

use super::Session;
use crate::common::clock::unix_millis;

const TOKEN_BYTES: usize = 32;
const ACCESS_TTL: Duration = Duration::from_secs(15 * 60);
const REFRESH_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);

fn new_token() -> Result<Vec<u8>, ErrorCode> {
    let mut token = vec![0; TOKEN_BYTES];
    getrandom::fill(&mut token).map_err(|_| ErrorCode::Internal)?;
    Ok(token)
}

impl Session {
    pub(super) fn accepts(&self, token: &[u8]) -> bool {
        !self.access_expired() && bool::from(self.current.access_token.ct_eq(token))
    }

    pub(super) fn rotate(&mut self) -> Result<(), ErrorCode> {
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

    pub(super) fn refresh(&mut self, input: &pb::RefreshSessionRequest) -> Result<(), ErrorCode> {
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
