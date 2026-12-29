//! Purpose-bound, short-lived email verification for registration and password changes.
use super::{
    charge, connection, normalize, password, rl, unavailable, unix_millis, DurableSessions,
    EmailAuth, ErrorCode, Response, TxOpts,
};
use crate::{common::valid_id, service::bot};
use mysql::prelude::Queryable;
use std::{
    net::IpAddr,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use uuid::Uuid;
use zeroize::Zeroizing;

const TTL: i64 = 300_000;
const COOLDOWN: i64 = 60_000;
const HOUR: i64 = 3_600_000;

static RESET_WORKERS: Semaphore = Semaphore::const_new(4);

// The recipient can submit a code before the provider returns its acknowledgement.
// Only a matching proof waits, without holding a database connection or a row lock.
static SENDING: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
static FINISHED: Condvar = Condvar::new();

struct Delivery(Vec<u8>);

impl Delivery {
    fn start(tag: Vec<u8>) -> Self {
        SENDING
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .push(tag.clone());
        Self(tag)
    }

    fn wait(tag: &[u8]) -> Result<(), ErrorCode> {
        let sending = SENDING.lock().unwrap_or_else(|x| x.into_inner());
        let (_guard, timeout) = FINISHED
            .wait_timeout_while(sending, Duration::from_secs(10), |pending| {
                pending.iter().any(|value| bool::from(value.ct_eq(tag)))
            })
            .unwrap_or_else(|x| x.into_inner());
        if timeout.timed_out() {
            return Err(ErrorCode::Unavailable);
        }
        Ok(())
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        SENDING
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .retain(|t| *t != self.0);
        FINISHED.notify_all();
    }
}

#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub(super) enum Purpose {
    Register = 1,
    Reset = 2,
}

impl Purpose {
    fn response(self, challenge_id: Vec<u8>, expires_at: i64, now: i64) -> Response {
        let resend_after_ms = (expires_at - TTL + COOLDOWN - now).clamp(0, COOLDOWN) as u32;
        match self {
            Self::Register => Response::RegistrationCode(rl::RegistrationCodeResponse {
                challenge_id,
                expires_at,
                resend_after_ms,
            }),
            Self::Reset => Response::PasswordResetCode(rl::PasswordResetCodeResponse {
                challenge_id,
                expires_at,
                resend_after_ms,
            }),
        }
    }
}

pub(super) struct Proof {
    purpose: Purpose,
    operation_id: Vec<u8>,
    challenge_id: Vec<u8>,
    email: String,
    code: Zeroizing<String>,
    password: Zeroizing<Vec<u8>>,
}

impl From<rl::RegisterRequest> for Proof {
    fn from(value: rl::RegisterRequest) -> Self {
        Self {
            purpose: Purpose::Register,
            operation_id: value.operation_id,
            challenge_id: value.challenge_id,
            email: value.email,
            code: Zeroizing::new(value.code),
            password: Zeroizing::new(value.password),
        }
    }
}

impl From<rl::ResetPasswordRequest> for Proof {
    fn from(value: rl::ResetPasswordRequest) -> Self {
        Self {
            purpose: Purpose::Reset,
            operation_id: value.operation_id,
            challenge_id: value.challenge_id,
            email: value.email,
            code: Zeroizing::new(value.code),
            password: Zeroizing::new(value.password),
        }
    }
}

fn random_code() -> Result<String, ErrorCode> {
    loop {
        let value = getrandom::u32().map_err(|_| ErrorCode::Internal)? & 0x000f_ffff;
        if value < 1_000_000 {
            return Ok(format!("{value:06}"));
        }
    }
}

type Issued = (Vec<u8>, Vec<u8>, i32, Vec<u8>, i64, bool);
type Challenge = (Vec<u8>, Vec<u8>, u8, Option<Vec<u8>>, bool);

impl EmailAuth {
    pub(super) fn issue(
        self: &Arc<Self>,
        device: &rl::Device,
        peer: IpAddr,
        purpose: Purpose,
        email: String,
        operation_id: Vec<u8>,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&operation_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let email = normalize(&email)?;
        let keys = &self.store.keys;
        let email_key = keys.tag(b"email", &[email.as_bytes()]);
        let now = unix_millis();
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        // All mail reservations take the same first lock. Never hold it across provider I/O.
        charge(&mut tx, keys.tag(b"global", &[]), 120, 600_000, now)?;
        let previous: Option<Issued> = tx
            .exec_first(
                "SELECT challenge_id, device_id, platform, operation_id, expires_ms, sent
             FROM ripple_challenges WHERE email_key = ? AND purpose = ? FOR UPDATE",
                (&email_key, purpose as u8),
            )
            .map_err(unavailable)?;
        if let Some((id, device_id, platform, operation, expires, sent)) = previous {
            if expires > now
                && operation == operation_id
                && device_id == device.device_id
                && platform == device.platform
            {
                if !sent && purpose == Purpose::Register {
                    return Err(ErrorCode::Unavailable);
                }
                return Ok(purpose.response(id, expires, now));
            }
            if expires - TTL + COOLDOWN > now {
                return Err(ErrorCode::RateLimited);
            }
        }
        charge(
            &mut tx,
            keys.tag(b"origin", &[peer.to_string().as_bytes()]),
            30,
            600_000,
            now,
        )?;
        charge(
            &mut tx,
            keys.tag(b"device", &[&device.device_id]),
            10,
            HOUR,
            now,
        )?;
        charge(&mut tx, keys.tag(b"recipient", &[&email_key]), 6, HOUR, now)?;

        // Reserve the same bounded work slot for every valid reset request, including unknown accounts.
        let delivery = if purpose == Purpose::Reset {
            let permit = RESET_WORKERS
                .try_acquire()
                .map_err(|_| ErrorCode::Unavailable)?;
            let registered = tx
                .exec_first::<i32, _, _>(
                    "SELECT user_id FROM ripple_accounts WHERE email_key=? AND user_id>=10000",
                    (&email_key,),
                )
                .map_err(unavailable)?
                .is_some();
            Some((permit, registered))
        } else {
            None
        };
        let code = Zeroizing::new(random_code()?);
        let id = Uuid::new_v4().as_bytes().to_vec();
        let tag = keys.tag(b"code", &[&[purpose as u8], &id, code.as_bytes()]);
        let sealed = keys.seal(&email_key, email.as_bytes())?;
        tx.exec_drop(
            "DELETE FROM ripple_challenges WHERE email_key = ? AND purpose = ?",
            (&email_key, purpose as u8),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "DELETE FROM ripple_challenges WHERE expires_ms <= ? LIMIT 32",
            (now,),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "DELETE FROM ripple_mail_limits WHERE starts_ms <= ? LIMIT 128",
            (now - HOUR,),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "INSERT INTO ripple_challenges (email_key, challenge_id, device_id, platform, operation_id,
             email_sealed, code_tag, attempts, expires_ms, purpose) VALUES (?, ?, ?, ?, ?, ?, ?, 5, ?, ?)",
            (&email_key, &id, &device.device_id, device.platform, &operation_id, sealed, &tag, now+TTL, purpose as u8),
        ).map_err(unavailable)?;
        let delivery =
            delivery.map(|(permit, registered)| (permit, registered, Delivery::start(tag)));
        tx.commit().map_err(unavailable)?;
        drop(conn);

        if let Some((permit, registered, delivery)) = delivery {
            // Keep the provider's network latency and failures out of the account-existence signal.
            let service = self.clone();
            let challenge = id.clone();
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let _delivery = delivery;
                if registered
                    && service
                        .deliver_code(&email, &code, &challenge, purpose)
                        .is_err()
                {
                    eprintln!("Password reset delivery unavailable");
                }
            });
        } else {
            self.deliver_code(&email, &code, &id, purpose)?;
        }
        Ok(purpose.response(id, now + TTL, unix_millis()))
    }

    fn deliver_code(
        &self,
        email: &str,
        code: &str,
        id: &[u8],
        purpose: Purpose,
    ) -> Result<(), ErrorCode> {
        self.mailer
            .send(email, code, purpose == Purpose::Reset)
            .map_err(|_| ErrorCode::Unavailable)?;
        let mut conn = connection(&self.store.pool)?;
        conn.exec_drop(
            "UPDATE ripple_challenges SET sent = TRUE WHERE challenge_id = ? AND purpose = ?",
            (id, purpose as u8),
        )
        .map_err(unavailable)?;
        if conn.affected_rows() != 1 {
            return Err(ErrorCode::Unavailable);
        }
        Ok(())
    }

    pub(super) fn complete(
        &self,
        device: &rl::Device,
        input: Proof,
    ) -> Result<Response, ErrorCode> {
        let password = input.password;
        if !valid_id(&input.operation_id)
            || !valid_id(&input.challenge_id)
            || !password::valid(&password)
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if input.code.len() != 6 || !input.code.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ErrorCode::InvalidCode);
        }
        let email = normalize(&input.email)?;
        let email_key = self.store.keys.tag(b"email", &[email.as_bytes()]);
        let expected = self.store.keys.tag(
            b"code",
            &[
                &[input.purpose as u8],
                &input.challenge_id,
                input.code.as_bytes(),
            ],
        );
        if input.purpose == Purpose::Reset {
            Delivery::wait(&expected)?;
        }
        let now = unix_millis();
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let (sealed, tag, attempts, operation, sent): Challenge = tx
            .exec_first(
                "SELECT email_sealed, code_tag, attempts, completed_operation, sent
             FROM ripple_challenges WHERE challenge_id = ? AND device_id = ? AND platform = ?
             AND expires_ms > ? AND email_key = ? AND purpose = ? FOR UPDATE",
                (
                    &input.challenge_id,
                    &device.device_id,
                    device.platform,
                    now,
                    &email_key,
                    input.purpose as u8,
                ),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::InvalidCode)?;
        if attempts == 0 {
            return Err(ErrorCode::InvalidCode);
        }
        if !bool::from(tag.ct_eq(&expected)) || !sent {
            tx.exec_drop(
                "UPDATE ripple_challenges SET attempts = attempts - 1 WHERE challenge_id = ?",
                (&input.challenge_id,),
            )
            .map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
            return Err(ErrorCode::InvalidCode);
        }
        let prior: Option<(i32, String)> = tx
            .exec_first(
                "SELECT user_id, password_hash FROM ripple_accounts WHERE email_key = ? FOR UPDATE",
                (&email_key,),
            )
            .map_err(unavailable)?;
        let success = match input.purpose {
            Purpose::Register => Response::Register(rl::RegisterResponse {}),
            Purpose::Reset => Response::ResetPassword(rl::ResetPasswordResponse {}),
        };
        // Bind the retry to the exact credential revision, including its fresh salt.
        // An earlier registration cannot be replayed against a later reset password.
        let completion = |hash: &str| {
            self.store.keys.tag(
                b"password-operation",
                &[&input.challenge_id, &input.operation_id, hash.as_bytes()],
            )
        };
        if let Some(operation) = operation {
            let (_, hash) = prior.ok_or(ErrorCode::InvalidCode)?;
            if !bool::from(operation.ct_eq(&completion(&hash))) {
                return Err(ErrorCode::InvalidCode);
            }
            return if password::matches(&password, &hash)? {
                Ok(success)
            } else {
                Err(ErrorCode::IdempotencyMismatch)
            };
        }
        let mut revoked = Vec::new();
        let completed;
        match (input.purpose, prior) {
            (Purpose::Register, Some(_)) => return Err(ErrorCode::Conflict),
            (Purpose::Register, None) => {
                let hash = password::hash(&password)?;
                completed = completion(&hash);
                tx.exec_drop(
                    "INSERT INTO ripple_accounts (email_key, email_sealed, created_ms, password_hash)
                     VALUES (?, ?, ?, ?)",
                    (&email_key, &sealed, now, hash),
                ).map_err(unavailable)?;
                let account = tx.last_insert_id().ok_or(ErrorCode::Internal)?;
                tx.exec_drop(
                    "INSERT INTO ripple_contact_locks(user_id) VALUES (?)",
                    (account,),
                )
                .map_err(unavailable)?;
                tx.exec_drop(
                    "INSERT INTO ripple_contacts(applicant_id,target_id,request_id,state,created_ms,updated_ms)
                     VALUES (?,?,UNHEX(LPAD(HEX(?),32,'0')),2,?,?)",
                    (bot::ID, account, account, now, now),
                ).map_err(unavailable)?;
            }
            (Purpose::Reset, Some((user_id, _))) if user_id >= 10000 => {
                let hash = password::hash(&password)?;
                completed = completion(&hash);
                tx.exec_drop(
                    "UPDATE ripple_accounts SET password_hash = ? WHERE user_id = ?",
                    (hash, user_id),
                )
                .map_err(unavailable)?;
                revoked = DurableSessions::revoke_all(&mut tx, user_id)?;
            }
            (Purpose::Reset, _) => return Err(ErrorCode::InvalidCode),
        }
        tx.exec_drop(
            "UPDATE ripple_challenges SET completed_operation = ? WHERE challenge_id = ?",
            (completed, &input.challenge_id),
        )
        .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        for identity in revoked {
            self.actions.credentials_changed(&identity, true);
            self.calls.credentials_changed(&identity, true);
            self.profile_events.revoke(&identity);
        }
        Ok(success)
    }
}
