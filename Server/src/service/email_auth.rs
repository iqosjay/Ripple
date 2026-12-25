//! The live mail path has its own accounts and never grants access to demo conversations.
use std::{io, net::IpAddr, sync::Arc};

use mysql::{prelude::Queryable, TxOpts};
use ripple_wire::pb::{
    self, request::Payload as Request, response::Payload as Response, ErrorCode,
};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use super::{auth_service::random_code, mailer::Mailer};
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::database::{self, connection, unavailable},
    session::{DurableSessions, Identity, Session},
};

const TTL: i64 = 300_000;
const COOLDOWN: i64 = 60_000;
const HOUR: i64 = 3_600_000;

pub(crate) struct EmailAuth {
    store: DurableSessions,
    groups: super::Groups,
    group_events: super::group_events::GroupEvents,
    mailer: Mailer,
}

pub(crate) struct EmailClient {
    service: Arc<EmailAuth>,
    device: pb::Device,
    peer: IpAddr,
    bound: Option<(Identity, pb::Account)>,
    group_watch: Option<super::group_events::GroupWatch>,
}

fn normalize(input: &str) -> Result<String, ErrorCode> {
    let address = input.trim().to_ascii_lowercase();
    let (name, host) = address.split_once('@').ok_or(ErrorCode::InvalidArgument)?;
    if ripple_wire::demo::USERS
        .iter()
        .any(|user| user.email == address)
        || address.len() > 254
        || name.len() > 64
        || !host.contains('.')
        || !name.split('.').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_%+-".contains(&c))
        })
        || !host.split('.').all(|s| {
            (1..=63).contains(&s.len())
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(address)
}

fn charge(
    tx: &mut impl Queryable,
    key: Vec<u8>,
    max: u32,
    window: i64,
    now: i64,
) -> Result<(), ErrorCode> {
    tx.exec_drop(
        "INSERT INTO ripple_mail_limits (scope_key, starts_ms, uses_count) VALUES (?, ?, 1)
         ON DUPLICATE KEY UPDATE uses_count = IF(starts_ms <= ?, 1, uses_count + 1),
         starts_ms = IF(starts_ms <= ?, ?, starts_ms)",
        (&key, now, now - window, now - window, now),
    )
    .map_err(unavailable)?;
    let count: u32 = tx
        .exec_first(
            "SELECT uses_count FROM ripple_mail_limits WHERE scope_key = ?",
            (key,),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::Internal)?;
    if count > max {
        return Err(ErrorCode::RateLimited);
    }
    Ok(())
}

type Issued = (Vec<u8>, Vec<u8>, i32, Vec<u8>, i64, bool);
type Challenge = (
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    u8,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
);

impl EmailAuth {
    pub(crate) fn load() -> io::Result<Arc<Self>> {
        let mailer = Mailer::load()?;
        let store = DurableSessions::open(database::open()?, false)?;
        let mut conn = store
            .pool
            .get_conn()
            .map_err(|_| io::Error::other("Cannot connect to local MySQL"))?;
        conn.query_drop(
            "SELECT a.user_id, c.login_operation, c.registered, l.uses_count
             FROM ripple_accounts a, ripple_challenges c, ripple_mail_limits l LIMIT 0",
        )
        .map_err(|_| io::Error::other("Apply the MySQL email authentication migration"))?;
        let groups = super::Groups::mysql(store.pool.clone(), true);
        Ok(Arc::new(Self {
            store,
            mailer,
            groups,
            group_events: Default::default(),
        }))
    }

    fn issue(
        &self,
        device: &pb::Device,
        peer: IpAddr,
        input: pb::SendEmailCodeRequest,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&input.operation_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let email = normalize(&input.email)?;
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
             FROM ripple_challenges WHERE email_key = ? FOR UPDATE",
                (&email_key,),
            )
            .map_err(unavailable)?;
        if let Some((id, device_id, platform, operation, expires, sent)) = previous {
            if expires > now
                && operation == input.operation_id
                && device_id == device.device_id
                && platform == device.platform
            {
                if !sent {
                    return Err(ErrorCode::Unavailable);
                }
                return Ok(code_response(id, expires, now));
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

        let code = random_code()?;
        let id = Uuid::new_v4().as_bytes().to_vec();
        let tag = keys.tag(b"code", &[&id, code.as_bytes()]);
        let sealed = keys.seal(&email_key, email.as_bytes())?;
        tx.exec_drop(
            "DELETE FROM ripple_challenges WHERE email_key = ?",
            (&email_key,),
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
             email_sealed, code_tag, attempts, expires_ms) VALUES (?, ?, ?, ?, ?, ?, ?, 5, ?)",
            (&email_key, &id, &device.device_id, device.platform, &input.operation_id, sealed, tag, now+TTL),
        ).map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        drop(conn);

        self.mailer
            .send(&email, &code)
            .map_err(|_| ErrorCode::Unavailable)?;
        let mut conn = connection(&self.store.pool)?;
        conn.exec_drop(
            "UPDATE ripple_challenges SET sent = TRUE WHERE challenge_id = ?",
            (&id,),
        )
        .map_err(unavailable)?;
        if conn.affected_rows() != 1 {
            return Err(ErrorCode::Unavailable);
        }
        Ok(code_response(id, now + TTL, unix_millis()))
    }

    fn login(
        &self,
        device: &pb::Device,
        input: pb::LoginRequest,
    ) -> Result<(Session, bool), ErrorCode> {
        if !valid_id(&input.operation_id) || !valid_id(&input.challenge_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        if input.code.len() != 6 || !input.code.bytes().all(|c| c.is_ascii_digit()) {
            return Err(ErrorCode::InvalidCode);
        }
        let now = unix_millis();
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let (email_key, sealed, tag, attempts, operation, session_id): Challenge = tx
            .exec_first(
                "SELECT email_key, email_sealed, code_tag, attempts, login_operation, session_id
             FROM ripple_challenges WHERE challenge_id = ? AND device_id = ? AND platform = ?
             AND sent = TRUE AND expires_ms > ? FOR UPDATE",
                (&input.challenge_id, &device.device_id, device.platform, now),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::InvalidCode)?;
        if attempts == 0
            || operation
                .as_ref()
                .is_some_and(|op| *op != input.operation_id)
        {
            return Err(ErrorCode::InvalidCode);
        }
        let expected = self
            .store
            .keys
            .tag(b"code", &[&input.challenge_id, input.code.as_bytes()]);
        if !bool::from(tag.ct_eq(&expected)) {
            tx.exec_drop(
                "UPDATE ripple_challenges SET attempts = attempts - 1 WHERE challenge_id = ?",
                (&input.challenge_id,),
            )
            .map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
            return Err(ErrorCode::InvalidCode);
        }
        if let Some(id) = session_id {
            let session = self.store.load(&mut tx, device, &id)?;
            if session.was_refreshed() {
                return Err(ErrorCode::InvalidCode);
            }
            let registered: bool = tx
                .exec_first(
                    "SELECT registered FROM ripple_challenges WHERE challenge_id = ?",
                    (&input.challenge_id,),
                )
                .map_err(unavailable)?
                .ok_or(ErrorCode::Internal)?;
            return Ok((session, registered));
        }
        let existing: Option<i32> = tx
            .exec_first(
                "SELECT user_id FROM ripple_accounts WHERE email_key = ?",
                (&email_key,),
            )
            .map_err(unavailable)?;
        let user_id = if let Some(id) = existing {
            id
        } else {
            tx.exec_drop(
                "INSERT INTO ripple_accounts (email_key, email_sealed, created_ms) VALUES (?, ?, ?)",
                (&email_key, &sealed, now),
            ).map_err(unavailable)?;
            tx.last_insert_id()
                .and_then(|id| i32::try_from(id).ok())
                .ok_or(ErrorCode::Internal)?
        };
        let email = String::from_utf8(self.store.keys.open(&email_key, sealed)?)
            .map_err(|_| ErrorCode::Internal)?;
        let account = pb::Account {
            email,
            profile: Some(pb::User {
                user_id,
                nickname: format!("Ripple {user_id}"),
                revision: 1,
                ..Default::default()
            }),
        };
        let session = Session::new(device.clone(), account)?;
        self.store.replace(&mut tx, &session)?;
        tx.exec_drop(
            "UPDATE ripple_challenges SET login_operation = ?, session_id = ?, registered = ?
             WHERE challenge_id = ?",
            (
                &input.operation_id,
                &session.current.session_id,
                existing.is_none(),
                &input.challenge_id,
            ),
        )
        .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok((session, existing.is_none()))
    }
}

fn code_response(id: Vec<u8>, expires: i64, now: i64) -> Response {
    Response::SendEmailCode(pb::SendEmailCodeResponse {
        challenge_id: id,
        expires_at: expires,
        resend_after_ms: (expires - TTL + COOLDOWN - now).clamp(0, COOLDOWN) as u32,
    })
}

impl EmailClient {
    pub(crate) fn new(service: Arc<EmailAuth>, device: pb::Device, peer: IpAddr) -> Self {
        Self {
            service,
            device,
            peer,
            bound: None,
            group_watch: None,
        }
    }

    pub(crate) fn request(&mut self, request: Request) -> Result<Response, ErrorCode> {
        match request {
            Request::SendEmailCode(input) if self.bound.is_none() => {
                self.service.issue(&self.device, self.peer, input)
            }
            Request::Login(input) if self.bound.is_none() => {
                let (session, registered) = self.service.login(&self.device, input)?;
                self.bind(&session)?;
                Ok(Response::Login(pb::LoginResponse {
                    registered,
                    session: Some(session.current),
                }))
            }
            Request::ResumeSession(_) | Request::RefreshSession(_) => {
                let session = self.service.store.recover(
                    &self.device,
                    self.bound.as_ref().map(|(identity, _)| identity),
                    &request,
                )?;
                self.bind(&session)?;
                if matches!(request, Request::ResumeSession(_)) {
                    Ok(Response::ResumeSession(pb::ResumeSessionResponse {
                        account: session.current.account,
                        session_id: session.current.session_id,
                    }))
                } else {
                    Ok(Response::RefreshSession(pb::RefreshSessionResponse {
                        session: Some(session.current),
                    }))
                }
            }
            other => {
                let (identity, account) = self.bound.as_ref().ok_or(ErrorCode::Unauthenticated)?;
                if matches!(other, Request::Logout(_)) {
                    self.service.store.logout(identity)?;
                    self.bound = None;
                    self.group_watch = None;
                    return Ok(Response::Logout(pb::LogoutResponse {}));
                }
                self.service.store.authorize(identity)?;
                if super::group_service::handles(&other) {
                    let user = account.profile.as_ref().ok_or(ErrorCode::Internal)?;
                    return self.service.groups.request(
                        user,
                        other,
                        &self.service.group_events,
                        &mut self.group_watch,
                    );
                }
                match other {
                    Request::ListContacts(_)
                    | Request::RequestContact(_)
                    | Request::DecideContact(_) => {
                        let uid = account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id;
                        super::contact_service::request(&self.service.store.pool, uid, other)
                    }
                    Request::GetProfile(_) => Ok(Response::GetProfile(pb::GetProfileResponse {
                        account: Some(account.clone()),
                    })),
                    Request::GetUpdates(input) if input.after_seq == 0 && input.limit <= 256 => {
                        Ok(Response::GetUpdates(pb::GetUpdatesResponse::default()))
                    }
                    Request::GetUpdates(_) => Err(ErrorCode::InvalidArgument),
                    _ => Err(ErrorCode::UnsupportedMethod),
                }
            }
        }
    }

    pub(crate) async fn next_group_event(&self) -> io::Result<()> {
        let (Some(watch), Some((identity, _))) = (&self.group_watch, &self.bound) else {
            return std::future::pending().await;
        };
        watch.wait().await;
        let service = self.service.clone();
        let identity = identity.clone();
        if database::run(move || Ok(service.store.authorize(&identity).is_ok())).await? {
            return Ok(());
        }
        std::future::pending().await
    }

    fn bind(&mut self, session: &Session) -> Result<(), ErrorCode> {
        self.group_watch = None;
        let account = session.current.account.clone().ok_or(ErrorCode::Internal)?;
        self.bound = Some((session.identity()?, account));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_canonical_ascii_recipient_is_allowed() {
        assert_eq!(normalize(" A+b@Example.Test ").unwrap(), "a+b@example.test");
        for input in [
            "ALICE@example.test",
            "bob@example.test",
            "a@b",
            "a..b@example.test",
            "x@-bad.test",
            "x@example.test\nextra",
            "a@x.test,b@y.test",
            "a@.test",
            "@x.test",
        ] {
            assert_eq!(normalize(input), Err(ErrorCode::InvalidArgument));
        }
    }
}
