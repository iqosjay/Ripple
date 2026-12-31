//! Registration and authenticated RPC dispatch for email accounts.
use std::{io, net::IpAddr, sync::Arc};

use super::password;
use mysql::{prelude::Queryable, TxOpts};
use ripple_wire::rl::{
    self, request::Payload as Request, response::Payload as Response, ErrorCode,
};
use zeroize::Zeroizing;

use super::mailer::Mailer;
use super::profile_events::{ProfileEvents, Watch};
use crate::repository::mysql_messages::MysqlMessages;
use crate::repository::profile_notifications::Scope;
use crate::repository::profile_repository as profiles;
use crate::{
    common::clock::unix_millis,
    repository::database::{self, connection, unavailable},
    session::{DurableSessions, Identity, Session},
};

mod challenge;
use challenge::{Proof, Purpose};

pub(crate) struct EmailAuth {
    store: DurableSessions,
    pub(super) bot: super::bot::Bot,
    pub(super) delivery: super::delivery::Delivery,
    actions: super::chat_actions::ChatActions,
    groups: super::Groups,
    pub(super) group_events: super::change_events::ChangeEvents,
    pub(super) inbox_events: super::change_events::ChangeEvents,
    pub(super) profile_events: ProfileEvents,
    calls: super::call_service::Calls,
    pub(super) files: Option<super::file_service::FileService>,
    mailer: Mailer,
}

pub(crate) struct EmailClient {
    service: Arc<EmailAuth>,
    device: rl::Device,
    peer: IpAddr,
    bound: Option<(Identity, rl::Account)>,
    group_watch: Option<super::change_events::ChangeWatch>,
    inbox_watch: Option<super::change_events::ChangeWatch>,
    actions: Option<super::chat_actions::Watch>,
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

impl EmailAuth {
    pub(crate) async fn deliver_call_records(&self) {
        self.calls
            .deliver_records(&self.store.pool, &self.inbox_events)
            .await;
    }

    pub(crate) async fn deliver_bot(&self) {
        self.bot.run(&self.store.pool, &self.inbox_events).await;
    }

    pub(crate) async fn deliver_messages(&self) {
        self.delivery
            .run(&self.store.pool, &self.inbox_events)
            .await;
    }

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
            "SELECT a.user_id,a.password_hash,c.purpose,c.completed_operation,l.uses_count,
                    p.profile,o.method,o.digest_version,o.request_digest,v.generation,
                    e.event_id,e.subject_id,e.revision,e.viewer_id,d.revision,
                    t.applicant_remark,t.target_remark,g.join_policy,r.read_ms,j.requested_ms,b.submitted_ms,
                    bc.enabled,bc.refill_ms,bt.question_id,bt.answer_id,
                    q.queue_id,q.request_digest,q.ready_ms,cap.pending_count,cap.pending_bytes
             FROM ripple_accounts a,ripple_challenges c,ripple_mail_limits l,
                  ripple_profiles p,ripple_profile_operations o,ripple_profile_access v,
                  ripple_profile_outbox e,ripple_dialogs d,ripple_contacts t,ripple_groups g,
                  ripple_group_reads r,ripple_group_requests j,ripple_bot_jobs b,
                  ripple_bot_chats bc,ripple_bot_turns bt,ripple_send_queue q,ripple_send_capacity cap LIMIT 0",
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
            bot: super::bot::Bot::load(),
            delivery: Default::default(),
            actions: Default::default(),
            store,
            mailer,
            groups,
            group_events: Default::default(),
            inbox_events: Default::default(),
            profile_events: Default::default(),
            calls: super::call_service::Calls::load()?,
        }))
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
        // Serialize admissions on the account's login bucket. An exclusive account
        // lock would block replacement behind a profile edit that must be revoked.
        let options =
            TxOpts::default().set_isolation_level(Some(mysql::IsolationLevel::ReadCommitted));
        let mut tx = conn.start_transaction(options).map_err(unavailable)?;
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

impl EmailClient {
    pub(crate) fn new(
        service: Arc<EmailAuth>,
        device: rl::Device,
        peer: IpAddr,
        _layer: u32,
    ) -> Self {
        Self {
            service,
            device,
            peer,
            actions: None,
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
            Request::RegistrationCode(input) if self.bound.is_none() => self.service.issue(
                &self.device,
                self.peer,
                Purpose::Register,
                input.email,
                input.operation_id,
            ),
            Request::Register(input) if self.bound.is_none() => {
                self.service.complete(&self.device, Proof::from(input))
            }
            Request::PasswordResetCode(input) if self.bound.is_none() => self.service.issue(
                &self.device,
                self.peer,
                Purpose::Reset,
                input.email,
                input.operation_id,
            ),
            Request::ResetPassword(input) if self.bound.is_none() => {
                self.service.complete(&self.device, Proof::from(input))
            }
            Request::PasswordLogin(input) if self.bound.is_none() => {
                let session = self
                    .service
                    .password_login(&self.device, self.peer, input)?;
                self.bind(&session)?;
                self.service
                    .actions
                    .credentials_changed(&session.identity()?, false);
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
                    self.service.inbox_events.publish(&[identity.key.user_id]);
                    self.service.calls.credentials_changed(identity, true);
                    self.service.actions.credentials_changed(identity, true);
                    self.actions = None;
                    self.calls = None;
                    self.bound = None;
                    self.group_watch = None;
                    self.inbox_watch = None;
                    self.profile_watch = None;
                    return Ok(Response::Logout(rl::LogoutResponse {}));
                }
                if let Err(code) = self.service.store.authorize(identity) {
                    if matches!(
                        code,
                        ErrorCode::SessionReplaced | ErrorCode::Unauthenticated
                    ) {
                        self.actions = None;
                    }
                    return Err(code);
                }
                let uid = account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id;
                if uid == super::bot::ID {
                    return Err(ErrorCode::PermissionDenied);
                }
                self.reply_scope = Scope::capture(&self.service.store.pool, uid, &other)?;
                if let Request::SetChatAction(input) = other {
                    return self
                        .actions
                        .as_mut()
                        .ok_or(ErrorCode::UnsupportedMethod)?
                        .set(&self.service.store.pool, input);
                }
                if let Request::PublishDeviceKey(input) = other {
                    return super::device_keys::publish(
                        &self.service.store.pool,
                        identity,
                        input.public_key,
                        &self.service.inbox_events,
                    );
                }
                if super::history_sync::handles(&other) {
                    return super::history_sync::request(
                        &self.service.store.pool,
                        identity,
                        other,
                        &self.service.inbox_events,
                    );
                }
                if let Request::GetDeviceKeys(input) = other {
                    return super::device_keys::get(
                        &self.service.store.pool,
                        identity,
                        input.peer_id,
                    );
                }
                if let Request::SyncDialogs(input) = other {
                    return super::dialog_service::sync(
                        &self.service.store.pool,
                        identity,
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
                        &self.service,
                        identity,
                        other,
                        self.actions.as_ref(),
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
                        .request(&self.service.store.pool, &self.service.inbox_events, other),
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
                    Request::GetUpdates(input) => {
                        MysqlMessages::updates(&self.service.store.pool, uid, input)
                            .map(Response::GetUpdates)
                    }
                    _ => Err(ErrorCode::UnsupportedMethod),
                }
            }
        }
    }

    pub(crate) fn write_permit(&self, packet: &rl::FramePacket) -> io::Result<Option<WritePermit>> {
        let scope = match packet {
            rl::FramePacket::Event(rl::Event::ChatAction(activity)) => {
                Scope::Friend(activity.peer_id)
            }
            rl::FramePacket::Event(rl::Event::ProfileChanged(change)) => {
                Scope::Audience(change.user_id)
            }
            rl::FramePacket::Event(rl::Event::ProfileAccessChanged(_)) => Scope::Session,
            rl::FramePacket::Response(Response::GetUpdates(page)) => Scope::updates(page),
            rl::FramePacket::Response(Response::Error(_)) => return Ok(None),
            rl::FramePacket::Response(_) if self.reply_scope.is_some() => self
                .reply_scope
                .clone()
                .ok_or(io::ErrorKind::PermissionDenied)?,
            rl::FramePacket::Response(
                Response::PasswordLogin(_)
                | Response::ResumeSession(_)
                | Response::RefreshSession(_)
                | Response::SendMessage(_)
                | Response::GetSendStatus(_)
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
            action = async {
                match &self.actions {
                    Some(watch) => watch.next(&self.service.store.pool).await,
                    None => std::future::pending().await,
                }
            } => return action,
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
        // Recovery on a bound connection is restricted to the same session. Keep its
        // active lease and rate limit through token rotation.
        if let Some(watch) = self.actions.as_mut() {
            watch.refresh(session.current.access_expires_at);
        } else {
            self.actions = Some(self.service.actions.subscribe(
                &identity,
                session.current.access_expires_at,
                &self.service.bot.changes,
            ));
        }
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
