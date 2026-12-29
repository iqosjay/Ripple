//! Registration and authenticated RPC dispatch for email accounts.
use std::{io, net::IpAddr, sync::Arc};

use super::password;
use mysql::{prelude::Queryable, TxOpts};
use ripple_wire::rl::{
    self, request::Payload as Request, response::Payload as Response, ErrorCode,
};
use subtle::ConstantTimeEq;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::mailer::Mailer;
use super::profile_events::{ProfileEvents, Watch};
use crate::repository::profile_notifications::Scope;
use crate::repository::profile_repository as profiles;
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
    bot: Box<dyn super::bot::ReplyProvider>,
    groups: super::Groups,
    pub(super) group_events: super::change_events::ChangeEvents,
    pub(super) inbox_events: super::change_events::ChangeEvents,
    pub(super) profile_events: ProfileEvents,
    calls: super::call_service::Calls,
    files: Option<super::file_service::FileService>,
    mailer: Mailer,
}

pub(crate) struct EmailClient {
    service: Arc<EmailAuth>,
    device: rl::Device,
    peer: IpAddr,
    bound: Option<(Identity, rl::Account)>,
    group_watch: Option<super::change_events::ChangeWatch>,
    inbox_watch: Option<super::change_events::ChangeWatch>,
    profile_watch: Option<Watch>,
    reply_scope: Option<Scope>,
    calls: Option<super::call_service::Endpoint>,
}

pub(crate) struct WritePermit {
    pool: mysql::Pool,
    identity: Identity,
    scope: Scope,
}

impl WritePermit {
    pub(crate) async fn verify(&self) -> io::Result<Result<(), ErrorCode>> {
        let pool = self.pool.clone();
        let identity = self.identity.clone();
        let scope = self.scope.clone();
        database::run(move || Ok(scope.verify(&pool, &identity))).await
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

fn normalize(input: &str) -> Result<String, ErrorCode> {
    ripple_wire::profile::normalized_email(input).ok_or(ErrorCode::InvalidArgument)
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
type Challenge = (Vec<u8>, Vec<u8>, u8, Option<Vec<u8>>);

impl EmailAuth {
    pub(crate) async fn deliver_profiles(self: &Arc<Self>) {
        self.profile_events.run(self.clone()).await;
    }

    pub(super) fn sessions(&self) -> &DurableSessions {
        &self.store
    }

    pub(crate) fn load() -> io::Result<Arc<Self>> {
        let mailer = Mailer::load()?;
        let pool = database::open()?;
        let mut conn = pool
            .get_conn()
            .map_err(|_| io::Error::other("Cannot connect to local MySQL"))?;
        // Reject a wrong schema before writing even the key verifier.
        conn.query_drop(
            "SELECT a.user_id,a.password_hash,c.registration_operation,l.uses_count,
                    p.profile,o.method,o.digest_version,o.request_digest,v.generation,
                    e.event_id,e.subject_id,e.revision,e.viewer_id,d.revision,
                    t.applicant_remark,t.target_remark,g.join_policy,r.read_ms,j.requested_ms
             FROM ripple_accounts a,ripple_challenges c,ripple_mail_limits l,
                  ripple_profiles p,ripple_profile_operations o,ripple_profile_access v,
                  ripple_profile_outbox e,ripple_dialogs d,ripple_contacts t,ripple_groups g,
                  ripple_group_reads r,ripple_group_requests j LIMIT 0",
        )
        .map_err(|_| io::Error::other("Check the fresh MySQL Layer 1 schema and grants"))?;
        drop(conn);
        let store = DurableSessions::open(pool)?;
        let groups = super::Groups::mysql(store.pool.clone(), true);
        let files = std::env::var_os("RIPPLE_EMAIL_MEDIA_DIR")
            .map(|path| {
                let directory = std::path::PathBuf::from(path);
                if !directory.is_absolute() {
                    return Err(io::Error::other("Email media directory must be absolute"));
                }
                super::file_service::FileService::mysql(store.pool.clone(), directory)
            })
            .transpose()?;
        Ok(Arc::new(Self {
            files,
            bot: Box::new(super::bot::Echo),
            store,
            mailer,
            groups,
            group_events: Default::default(),
            inbox_events: Default::default(),
            profile_events: Default::default(),
            calls: super::call_service::Calls::load()?,
        }))
    }

    fn issue(
        &self,
        device: &rl::Device,
        peer: IpAddr,
        input: rl::RegistrationCodeRequest,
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

    fn register(
        &self,
        device: &rl::Device,
        input: rl::RegisterRequest,
    ) -> Result<Response, ErrorCode> {
        let password = Zeroizing::new(input.password);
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
        let now = unix_millis();
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let (sealed, tag, attempts, operation): Challenge = tx
            .exec_first(
                "SELECT email_sealed, code_tag, attempts, registration_operation
             FROM ripple_challenges WHERE challenge_id = ? AND device_id = ? AND platform = ?
             AND sent = TRUE AND expires_ms > ? AND email_key = ? FOR UPDATE",
                (
                    &input.challenge_id,
                    &device.device_id,
                    device.platform,
                    now,
                    &email_key,
                ),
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
        let prior: Option<String> = tx
            .exec_first(
                "SELECT password_hash FROM ripple_accounts WHERE email_key = ?",
                (&email_key,),
            )
            .map_err(unavailable)?;
        if let Some(hash) = prior {
            // Only the identical, verified registration can replay a lost response.
            if operation.is_none() {
                return Err(ErrorCode::Conflict);
            }
            if !password::matches(&password, &hash)? {
                return Err(ErrorCode::IdempotencyMismatch);
            }
        } else {
            if operation.is_some() {
                return Err(ErrorCode::InvalidCode);
            }
            let hash = password::hash(&password)?;
            tx.exec_drop(
                "INSERT INTO ripple_accounts (email_key, email_sealed, created_ms, password_hash)
                 VALUES (?, ?, ?, ?)",
                (&email_key, &sealed, now, hash),
            )
            .map_err(unavailable)?;
            let account = tx.last_insert_id().ok_or(ErrorCode::Internal)?;
            tx.exec_drop(
                "INSERT INTO ripple_contact_locks(user_id) VALUES (?)",
                (account,),
            )
            .map_err(unavailable)?;
            tx.exec_drop(
                "INSERT INTO ripple_contacts(applicant_id,target_id,request_id,state,created_ms,updated_ms)
                 VALUES (?,?,UNHEX(LPAD(HEX(?),32,'0')),2,?,?)",
                (super::bot::ID, account, account, now, now)
            ).map_err(unavailable)?;
            tx.exec_drop(
                "UPDATE ripple_challenges SET registration_operation = ? WHERE challenge_id = ?",
                (&input.operation_id, &input.challenge_id),
            )
            .map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
        }
        Ok(Response::Register(rl::RegisterResponse {}))
    }

    fn find_user(&self, viewer: i32, input: rl::FindUserRequest) -> Result<Response, ErrorCode> {
        use rl::find_user_request::Query;
        let query = input.query.ok_or(ErrorCode::InvalidArgument)?;
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        // Count misses too. Use a separate bucket from mail delivery and sign-in.
        let key = self.store.keys.tag(b"find-user", &[&viewer.to_be_bytes()]);
        charge(&mut tx, key, 30, 60_000, unix_millis())?;
        let found: Option<i32> = match query {
            Query::UserId(id) if id > 0 => {
                tx.exec_first("SELECT user_id FROM ripple_accounts WHERE user_id=?", (id,))
            }
            Query::Email(value) => {
                let address = normalize(&value)?;
                let key = self.store.keys.tag(b"email", &[address.as_bytes()]);
                tx.exec_first(
                    "SELECT user_id FROM ripple_accounts WHERE email_key=?",
                    (key,),
                )
            }
            _ => return Err(ErrorCode::InvalidArgument),
        }
        .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(Response::FindUser(rl::FindUserResponse {
            user: Some(profiles::get(&mut conn, found.ok_or(ErrorCode::NotFound)?)?),
        }))
    }

    fn password_login(
        &self,
        device: &rl::Device,
        peer: IpAddr,
        input: rl::PasswordLoginRequest,
    ) -> Result<Session, ErrorCode> {
        let password = Zeroizing::new(input.password);
        let email = normalize(&input.email)?;
        if !password::valid(&password) {
            return Err(ErrorCode::Unauthenticated);
        }
        let keys = &self.store.keys;
        let email_key = keys.tag(b"email", &[email.as_bytes()]);
        let mut conn = connection(&self.store.pool)?;
        let now = unix_millis();
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        charge(&mut tx, keys.tag(b"sign-in-global", &[]), 300, 60_000, now)?;
        charge(
            &mut tx,
            keys.tag(b"sign-in-origin", &[peer.to_string().as_bytes()]),
            60,
            600_000,
            now,
        )?;
        charge(
            &mut tx,
            keys.tag(b"sign-in-account", &[&email_key]),
            10,
            600_000,
            now,
        )?;
        tx.query_drop("DELETE FROM ripple_mail_limits WHERE starts_ms < UNIX_TIMESTAMP() * 1000 - 3600000 LIMIT 32").map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        let row: Option<(i32, String)> = conn
            .exec_first(
                "SELECT user_id, password_hash FROM ripple_accounts WHERE email_key = ?",
                (&email_key,),
            )
            .map_err(unavailable)?;
        drop(conn);
        let Some((user_id, hash)) = row else {
            // Unknown accounts incur the same work and produce the same public failure.
            password::hash(&password)?;
            return Err(ErrorCode::Unauthenticated);
        };
        if !password::matches(&password, &hash)? {
            return Err(ErrorCode::Unauthenticated);
        }
        let account = rl::Account {
            email,
            profile: Some(profiles::get(&mut connection(&self.store.pool)?, user_id)?),
        };
        let session = Session::new(device.clone(), account)?;
        let mut conn = connection(&self.store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        // Serialize simultaneous platform replacements without holding a row lock during Argon2.
        tx.exec_first::<u32, _, _>(
            "SELECT uses_count FROM ripple_mail_limits WHERE scope_key=? FOR UPDATE",
            (keys.tag(b"sign-in-account", &[&email_key]),),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::Unavailable)?;
        tx.exec_first::<i32, _, _>(
            "SELECT user_id FROM ripple_accounts WHERE user_id=? AND password_hash=? FOR SHARE",
            (user_id, hash),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::Unauthenticated)?;
        self.store.replace(&mut tx, &session)?;
        tx.commit().map_err(unavailable)?;
        Ok(session)
    }
}

fn code_response(id: Vec<u8>, expires: i64, now: i64) -> Response {
    Response::RegistrationCode(rl::RegistrationCodeResponse {
        challenge_id: id,
        expires_at: expires,
        resend_after_ms: (expires - TTL + COOLDOWN - now).clamp(0, COOLDOWN) as u32,
    })
}

impl EmailClient {
    pub(crate) fn new(service: Arc<EmailAuth>, device: rl::Device, peer: IpAddr) -> Self {
        Self {
            service,
            device,
            peer,
            bound: None,
            group_watch: None,
            inbox_watch: None,
            profile_watch: None,
            reply_scope: None,
            calls: None,
        }
    }

    pub(crate) fn request(&mut self, request: Request) -> Result<Response, ErrorCode> {
        self.reply_scope = None;
        match request {
            Request::RegistrationCode(input) if self.bound.is_none() => {
                self.service.issue(&self.device, self.peer, input)
            }
            Request::Register(input) if self.bound.is_none() => {
                self.service.register(&self.device, input)
            }
            Request::PasswordLogin(input) if self.bound.is_none() => {
                let session = self
                    .service
                    .password_login(&self.device, self.peer, input)?;
                self.bind(&session)?;
                self.service
                    .calls
                    .credentials_changed(&session.identity()?, false);
                Ok(Response::PasswordLogin(rl::PasswordLoginResponse {
                    session: Some(session.current),
                }))
            }
            Request::ResumeSession(_) | Request::RefreshSession(_) => {
                let mut session = self.service.store.recover(
                    &self.device,
                    self.bound.as_ref().map(|(identity, _)| identity),
                    &request,
                )?;
                if let Some(account) = session.current.account.as_mut() {
                    let id = account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id;
                    account.profile = Some(profiles::get(
                        &mut connection(&self.service.store.pool)?,
                        id,
                    )?);
                }
                self.bind(&session)?;
                if matches!(request, Request::ResumeSession(_)) {
                    Ok(Response::ResumeSession(rl::ResumeSessionResponse {
                        account: session.current.account,
                        session_id: session.current.session_id,
                    }))
                } else {
                    Ok(Response::RefreshSession(rl::RefreshSessionResponse {
                        session: Some(session.current),
                    }))
                }
            }
            other => {
                let (identity, account) = self.bound.as_ref().ok_or(ErrorCode::Unauthenticated)?;
                if matches!(other, Request::Logout(_)) {
                    self.service.store.logout(identity)?;
                    self.service.calls.credentials_changed(identity, true);
                    self.calls = None;
                    self.bound = None;
                    self.group_watch = None;
                    self.inbox_watch = None;
                    self.profile_watch = None;
                    return Ok(Response::Logout(rl::LogoutResponse {}));
                }
                self.service.store.authorize(identity)?;
                let uid = account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id;
                if uid == super::bot::ID {
                    return Err(ErrorCode::PermissionDenied);
                }
                self.reply_scope = Scope::capture(&self.service.store.pool, uid, &other)?;
                if let Request::SyncDialogs(input) = other {
                    return super::dialog_service::sync(
                        &self.service.store.pool,
                        uid,
                        input,
                        &self.service.inbox_events,
                    );
                }
                if let Request::DownloadChunk(input) = &other {
                    if let Some(rl::download_chunk_request::Source::Message(key)) = input.source {
                        if (1..=i64::from(i32::MAX)).contains(&key.conversation_id) {
                            let message = self.service.groups.file_message(uid, key)?;
                            return self
                                .service
                                .files
                                .as_ref()
                                .ok_or(ErrorCode::UnsupportedMethod)?
                                .download_message(
                                    input.clone(),
                                    message.sender_id,
                                    message.body.as_ref().ok_or(ErrorCode::Internal)?,
                                );
                        }
                    }
                }
                if super::direct_service::handles(&other) {
                    return super::direct_service::request(
                        &self.service.store.pool,
                        uid,
                        other,
                        &self.service.inbox_events,
                        self.service.files.as_ref(),
                        self.service.bot.as_ref(),
                    );
                }
                if super::group_service::handles(&other) {
                    let user = profiles::get(&mut connection(&self.service.store.pool)?, uid)?;
                    let reply = self.service.groups.request(
                        &user,
                        other,
                        &self.service.group_events,
                        &mut self.group_watch,
                        self.service.files.as_ref(),
                    )?;
                    if matches!(
                        reply,
                        Response::JoinGroup(_)
                            | Response::DecideJoin(_)
                            | Response::LeaveGroup(_)
                            | Response::DissolveGroup(_)
                    ) {
                        self.service.profile_events.wake();
                    }
                    return Ok(reply);
                }
                match other {
                    Request::SetContactRemark(input) => super::contact_service::set_remark(
                        &self.service.store.pool,
                        uid,
                        input,
                        &self.service.inbox_events,
                    ),
                    Request::WatchCalls(request) => {
                        self.service
                            .calls
                            .watch(&mut self.calls, identity, request.enabled)
                    }
                    Request::StartCall(_) | Request::ChangeCall(_) | Request::SendSignal(_) => self
                        .calls
                        .as_ref()
                        .ok_or(ErrorCode::PermissionDenied)?
                        .request(&self.service.store.pool, other),
                    Request::FindUser(input) => self.service.find_user(uid, input),
                    Request::ListContacts(ref input) => {
                        if !input.watch_changes {
                            self.inbox_watch = None;
                        } else if self.inbox_watch.is_none() {
                            self.inbox_watch = Some(self.service.inbox_events.subscribe(uid));
                        }
                        super::contact_service::request(
                            &self.service.store.pool,
                            uid,
                            other,
                            &self.service.inbox_events,
                        )
                    }
                    Request::RequestContact(_) | Request::DecideContact(_) => {
                        let reply = super::contact_service::request(
                            &self.service.store.pool,
                            uid,
                            other,
                            &self.service.inbox_events,
                        )?;
                        self.service.profile_events.wake();
                        Ok(reply)
                    }
                    Request::GetProfile(_) => {
                        let mut current = account.clone();
                        current.profile = Some(profiles::get(
                            &mut connection(&self.service.store.pool)?,
                            uid,
                        )?);
                        Ok(Response::GetProfile(rl::GetProfileResponse {
                            account: Some(current),
                        }))
                    }
                    Request::UpdateProfile(input) => {
                        let profile = super::profile_service::update(
                            &self.service.store.pool,
                            self.service.files.as_ref(),
                            identity,
                            input,
                        )?;
                        self.service.profile_events.wake();
                        Ok(Response::UpdateProfile(rl::UpdateProfileResponse {
                            profile: Some(profile),
                        }))
                    }
                    Request::GetUpdates(input) if input.after_seq == 0 && input.limit <= 256 => {
                        Ok(Response::GetUpdates(rl::GetUpdatesResponse::default()))
                    }
                    Request::GetUpdates(_) => Err(ErrorCode::InvalidArgument),
                    _ => Err(ErrorCode::UnsupportedMethod),
                }
            }
        }
    }

    pub(crate) fn write_permit(&self, packet: &rl::FramePacket) -> io::Result<Option<WritePermit>> {
        let scope = match packet {
            rl::FramePacket::Event(rl::Event::ProfileChanged(change)) => {
                Scope::Audience(change.user_id)
            }
            rl::FramePacket::Event(rl::Event::ProfileAccessChanged(_)) => Scope::Session,
            rl::FramePacket::Response(Response::Error(_)) => return Ok(None),
            rl::FramePacket::Response(_) if self.reply_scope.is_some() => self
                .reply_scope
                .clone()
                .ok_or(io::ErrorKind::PermissionDenied)?,
            rl::FramePacket::Response(
                Response::PasswordLogin(_)
                | Response::ResumeSession(_)
                | Response::RefreshSession(_)
                | Response::FindUser(_)
                | Response::GetProfile(_)
                | Response::UpdateProfile(_)
                | Response::RequestContact(_)
                | Response::DecideContact(_)
                | Response::JoinGroup(_)
                | Response::DecideJoin(_),
            ) => Scope::Session,
            _ => return Ok(None),
        };
        let (identity, _) = self.bound.as_ref().ok_or(io::ErrorKind::PermissionDenied)?;
        Ok(Some(WritePermit {
            pool: self.service.store.pool.clone(),
            identity: identity.clone(),
            scope,
        }))
    }

    pub(crate) async fn next_event(&self) -> io::Result<rl::event::Payload> {
        let Some((identity, _)) = &self.bound else {
            return std::future::pending().await;
        };
        async fn wait(
            watch: &Option<super::change_events::ChangeWatch>,
        ) -> super::change_events::PendingChange<'_> {
            match watch {
                Some(watch) => watch.wait().await,
                None => std::future::pending().await,
            }
        }
        let (notice, event) = tokio::select! {
            profile = async {
                match &self.profile_watch {
                    Some(watch) => watch.next().await,
                    None => std::future::pending().await,
                }
            } => return Ok(profile),
            call = async {
                match &self.calls {
                    Some(endpoint) => endpoint.event(&self.service, identity).await,
                    None => std::future::pending().await,
                }
            } => return call,
            change = wait(&self.group_watch) => (change, rl::event::Payload::GroupListChanged(rl::GroupListChanged {})),
            change = wait(&self.inbox_watch) => (change, rl::event::Payload::InboxChanged(rl::InboxChanged {})),
        };
        let service = self.service.clone();
        let identity = identity.clone();
        let authorized =
            database::run(move || Ok(service.store.authorize(&identity).is_ok())).await?;
        notice.consume();
        if authorized {
            return Ok(event);
        }
        std::future::pending().await
    }

    fn bind(&mut self, session: &Session) -> Result<(), ErrorCode> {
        self.group_watch = None;
        self.inbox_watch = None;
        let account = session.current.account.clone().ok_or(ErrorCode::Internal)?;
        let identity = session.identity()?;
        self.profile_watch = Some(self.service.profile_events.subscribe(&identity));
        self.bound = Some((identity, account));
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
