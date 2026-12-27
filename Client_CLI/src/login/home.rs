//! Email accounts use the same validated commands in interactive and redirected sessions.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Groups,
    Contacts,
    Me,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Show(Tab),
    Add(i32),
    Find(String),
    AddEmail(String),
    Bio(String),
    Decide {
        peer: i32,
        application: i64,
        accept: bool,
    },
    Logout,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Relation {
    Incoming,
    Outgoing,
    Friend,
}

#[derive(Debug)]
pub(super) struct Contact {
    pub id: i32,
    pub nickname: String,
    pub bio: String,
    pub relation: Relation,
    application: i64,
}

impl Contact {
    pub(super) fn parse(uid: i32, c: pb::Contact) -> io::Result<Self> {
        let (other, incoming) = if c.target_id == uid {
            (c.applicant_id, true)
        } else if c.applicant_id == uid {
            (c.target_id, false)
        } else {
            return Err(unexpected());
        };
        let relation = match c.state() {
            pb::ContactState::Pending if incoming => Relation::Incoming,
            pb::ContactState::Pending => Relation::Outgoing,
            pb::ContactState::Accepted => Relation::Friend,
            _ => return Err(unexpected()),
        };
        let user = c.peer.ok_or_else(unexpected)?;
        if (other < 10_000 && (other != 1 || relation != Relation::Friend))
            || other == uid
            || other != user.user_id
            || !ripple_wire::profile::valid_bio(&user.bio)
            || c.application_id <= 0
        {
            return Err(unexpected());
        }
        Ok(Self {
            id: other,
            bio: user.bio,
            nickname: if relation == Relation::Friend && other != 1 && !c.remark.trim().is_empty() {
                clean(&c.remark)
            } else {
                clean(&user.nickname)
            },
            relation,
            application: c.application_id,
        })
    }

    pub fn decision(&self, accept: bool) -> Option<Action> {
        (self.relation == Relation::Incoming).then_some(Action::Decide {
            peer: self.id,
            application: self.application,
            accept,
        })
    }
}

pub(super) struct Home {
    pub uid: i32,
    pub name: String,
    pub email: String,
    pub bio: String,
    pub contacts: Vec<Contact>,
    pub groups: Vec<pb::Group>,
    pub notice: String,
    pub direct: direct::Thread,
    pub drafts: drafts::Drafts,
    pub unread: std::collections::HashMap<i32, u64>,
}

pub(super) fn display_bio(bio: &str) -> &str {
    if bio.is_empty() {
        "这家伙很懒，什么东西都没有留下~"
    } else {
        bio
    }
}

pub(super) fn user_id(value: &str) -> Option<i32> {
    value
        .parse::<i32>()
        .ok()
        .filter(|id| (*id == 1 || *id >= 10_000) && id.to_string() == value)
}

pub(super) fn message(error: &pb::Error) -> String {
    match error.code() {
        pb::ErrorCode::NotFound => "找不到该用户或申请",
        pb::ErrorCode::AlreadyDecided => "该申请已在其他设备上处理",
        pb::ErrorCode::Conflict => "已是联系人或已有待处理申请",
        pb::ErrorCode::InvalidArgument => "用户 ID 或申请无效",
        pb::ErrorCode::RateLimited => "操作过于频繁，请稍后再试",
        pb::ErrorCode::UnsupportedMethod => "当前服务端尚不支持此操作",
        _ => return error.code().as_str_name().to_owned(),
    }
    .into()
}

impl Home {
    pub fn new(uid: i32) -> Self {
        Self {
            uid,
            name: String::new(),
            email: String::new(),
            bio: String::new(),
            contacts: vec![],
            groups: vec![],
            notice: String::new(),
            direct: Default::default(),
            drafts: Default::default(),
            unread: Default::default(),
        }
    }

    pub async fn load<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        tab: Tab,
    ) -> io::Result<()> {
        let (method, payload) = match tab {
            Tab::Contacts => (
                Method::ListContacts,
                Request::ListContacts(pb::ListContactsRequest {
                    watch_changes: client.watching,
                    ..Default::default()
                }),
            ),
            Tab::Groups => (
                Method::ListGroups,
                Request::ListGroups(pb::ListGroupsRequest {
                    watch_changes: client.watching,
                    ..Default::default()
                }),
            ),
            Tab::Me => (Method::GetProfile, Request::GetProfile(Default::default())),
        };
        match client.authorized(vault, method, payload).await? {
            Response::GetProfile(reply) if tab == Tab::Me => {
                let account = reply.account.ok_or_else(unexpected)?;
                if account_id(&account)? != self.uid {
                    return Err(unexpected());
                }
                let profile = account.profile.ok_or_else(unexpected)?;
                self.name = clean(&profile.nickname);
                self.bio = clean(&profile.bio);
                self.email = clean(&account.email);
            }
            Response::ListGroups(reply) if tab == Tab::Groups => {
                self.groups = reply.groups;
                for group in &mut self.groups {
                    if group.group_id <= 0 || group.dissolved {
                        return Err(unexpected());
                    }
                    group.name = clean(&group.name);
                }
            }
            Response::ListContacts(reply) if tab == Tab::Contacts => {
                let mut contacts = reply
                    .contacts
                    .into_iter()
                    .map(|contact| Contact::parse(self.uid, contact))
                    .collect::<io::Result<Vec<_>>>()?;
                contacts.sort_by_key(|c| c.relation);
                self.contacts = contacts;
                if client.watching {
                    self.inbox(client, vault).await?;
                    self.pull_drafts(client, vault).await?;
                }
            }
            Response::Error(e) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub async fn execute<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        action: Action,
    ) -> io::Result<bool> {
        self.notice.clear();
        if matches!(action, Action::Quit | Action::Logout) {
            self.flush_drafts(client, vault).await?;
        }
        let action = match action {
            Action::Bio(bio) => {
                let payload = Request::UpdateProfile(pb::UpdateProfileRequest {
                    operation_id: operation(),
                    bio: Some(bio),
                    ..Default::default()
                });
                match client
                    .authorized(vault, Method::UpdateProfile, payload)
                    .await?
                {
                    Response::UpdateProfile(reply) => {
                        let me = reply.profile.ok_or_else(unexpected)?;
                        if me.user_id != self.uid || !ripple_wire::profile::valid_bio(&me.bio) {
                            return Err(unexpected());
                        }
                        self.bio = me.bio;
                        self.notice = "个签已更新".into();
                    }
                    Response::Error(error) => self.notice = message(&error),
                    _ => return Err(unexpected()),
                }
                return Ok(false);
            }
            Action::Find(ref key) | Action::AddEmail(ref key) => {
                let query = ripple_wire::profile::lookup(key).ok_or_else(unexpected)?;
                let payload = Request::FindUser(pb::FindUserRequest { query: Some(query) });
                let user = match client.authorized(vault, Method::FindUser, payload).await? {
                    Response::FindUser(reply) => reply.user.ok_or_else(unexpected)?,
                    Response::Error(error) => {
                        self.notice = message(&error);
                        return Ok(false);
                    }
                    _ => return Err(unexpected()),
                };
                if (user.user_id < 10000 && user.user_id != 1)
                    || !ripple_wire::profile::valid_bio(&user.bio)
                    || user_id(key).is_some_and(|expected| user.user_id != expected)
                {
                    return Err(unexpected());
                }
                if matches!(action, Action::Find(_)) {
                    self.notice = format!(
                        "#{}  {}  ·  {}",
                        user.user_id,
                        clean(&user.nickname),
                        display_bio(&user.bio)
                    );
                    return Ok(false);
                }
                Action::Add(user.user_id)
            }
            other => other,
        };
        let (method, payload) = match action {
            Action::Find(_) | Action::AddEmail(_) | Action::Bio(_) => unreachable!(),
            Action::Quit => return Ok(true),
            Action::Show(tab) => {
                self.load(client, vault, tab).await?;
                return Ok(false);
            }
            Action::Logout => (Method::Logout, Request::Logout(pb::LogoutRequest {})),
            Action::Add(peer) => {
                if peer == self.uid || peer < 10_000 || self.contacts.iter().any(|c| c.id == peer) {
                    self.notice = "不能添加自己或重复申请".into();
                    return Ok(false);
                }
                (
                    Method::RequestContact,
                    Request::RequestContact(pb::RequestContactRequest {
                        target_id: peer,
                        operation_id: operation(),
                    }),
                )
            }
            Action::Decide {
                peer,
                application,
                accept,
            } => {
                if !self
                    .contacts
                    .iter()
                    .any(|c| c.id == peer && c.decision(accept).as_ref() == Some(&action))
                {
                    self.notice = "没有对应的待处理申请".into();
                    return Ok(false);
                }
                (
                    Method::DecideContact,
                    Request::DecideContact(pb::DecideContactRequest {
                        application_id: application,
                        accept: Some(accept),
                        operation_id: operation(),
                    }),
                )
            }
        };
        match (
            action.clone(),
            client.authorized(vault, method, payload).await?,
        ) {
            (Action::Logout, Response::Logout(_)) => {
                vault.clear()?;
                return Ok(true);
            }
            (Action::Add(peer), Response::RequestContact(reply)) => {
                let sent = Contact::parse(self.uid, reply.contact.ok_or_else(unexpected)?)?;
                if sent.relation != Relation::Outgoing || sent.id != peer {
                    return Err(unexpected());
                }
                self.notice = format!("已向 #{peer} 发送申请");
            }
            (
                Action::Decide {
                    peer,
                    application,
                    accept,
                },
                Response::DecideContact(reply),
            ) => {
                let c = reply.contact.ok_or_else(unexpected)?;
                let state = if accept {
                    pb::ContactState::Accepted
                } else {
                    pb::ContactState::Rejected
                };
                if c.application_id != application
                    || c.applicant_id != peer
                    || c.target_id != self.uid
                    || c.state() != state
                {
                    return Err(unexpected());
                }
                self.notice = format!("已{} #{peer} 的申请", if accept { "同意" } else { "拒绝" });
            }
            (_, Response::Error(e)) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        if action != Action::Logout {
            self.load(client, vault, Tab::Contacts).await?;
        }
        Ok(false)
    }

    pub fn command(&self, line: &str) -> Option<Action> {
        let raw = line.trim().trim_start_matches('/');
        if let Some((verb, text)) = raw.split_once(char::is_whitespace) {
            if verb.eq_ignore_ascii_case("bio") {
                let bio = text.trim();
                return ripple_wire::profile::valid_bio(bio).then(|| Action::Bio(bio.to_owned()));
            }
        }
        let line = raw.to_ascii_lowercase();
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["p" | "profile"] => Some(Action::Show(Tab::Me)),
            ["g" | "groups"] => Some(Action::Show(Tab::Groups)),
            ["c" | "contacts"] => Some(Action::Show(Tab::Contacts)),
            ["q" | "quit"] => Some(Action::Quit),
            ["l" | "logout"] => Some(Action::Logout),
            ["clear-bio"] => Some(Action::Bio(String::new())),
            ["find", key] => ripple_wire::profile::lookup(key).map(|_| Action::Find((*key).into())),
            ["a" | "add", email] if email.contains('@') => {
                ripple_wire::profile::normalized_email(email).map(Action::AddEmail)
            }
            ["a" | "add", id] => Some(Action::Add(user_id(id)?)),
            [verb @ ("accept" | "decline"), id] => {
                let peer = user_id(id)?;
                self.contacts
                    .iter()
                    .find(|c| c.id == peer)?
                    .decision(*verb == "accept")
            }
            _ => None,
        }
    }

    pub async fn lines<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        const HELP: &str = concat!(
            "P Profile | C Contacts | G Groups | /find <id|email> | /add <id|email> | /bio <text> | /clear-bio | accept <user-id> | ",
            "decline <user-id> | /chat <user-id> | /group <group-id> | /draft [text] | /clear-draft | ",
            "/send [text] | /file <path> | /save <id> <path> | /back | Q Close | L Sign out"
        );
        println!("  Ripple   /   Account #{}\n  {HELP}", self.uid);
        println!("  {}  |  {}", self.name, self.email);
        loop {
            let line = match client.prompt("Ripple > ", read_line).await {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return self.flush_drafts(client, vault).await
                }
                result => result?,
            };
            let command = line.trim_end_matches(['\r', '\n']);
            self.notice.clear();
            if let Some(id) = command.strip_prefix("/chat ").and_then(user_id) {
                self.load(client, vault, Tab::Contacts).await?;
                self.open(client, vault, id).await?;
            } else if let Some(id) = command
                .strip_prefix("/group ")
                .and_then(|id| id.parse::<i32>().ok())
                .filter(|id| *id > 0)
            {
                self.load(client, vault, Tab::Groups).await?;
                self.open(client, vault, -id).await?;
            } else if command == "/back" {
                self.save_draft(client, vault, self.direct.peer).await?;
                self.direct = Default::default();
                continue;
            } else if self.direct.peer != 0
                && (command == "/draft"
                    || command.starts_with("/draft ")
                    || command == "/clear-draft")
            {
                let room = self.direct.peer;
                if command == "/draft" {
                    self.pull_drafts(client, vault).await?;
                } else {
                    self.edit_draft(room, command.strip_prefix("/draft ").unwrap_or_default());
                    self.save_draft(client, vault, room).await?;
                }
                if self.notice.is_empty() {
                    let text = crate::console::display_input(self.drafts.text(room));
                    println!("  Draft #{}  {text}", room.abs());
                    continue;
                }
            } else if command == "/send" && self.direct.peer != 0 {
                let text = self.drafts.text(self.direct.peer).to_owned();
                self.send(client, vault, &text).await?;
            } else if let Some(text) = command.strip_prefix("/send ") {
                self.send(client, vault, text).await?;
            } else if let Some(path) = command.strip_prefix("/file ") {
                self.attach(client, vault, path).await?;
            } else if let Some((id, path)) = command
                .strip_prefix("/save ")
                .and_then(|args| args.split_once(' '))
            {
                if let Ok(id) = id.parse::<i64>() {
                    self.download(client, vault, id, Some(path.to_owned()))
                        .await?;
                } else {
                    self.notice = "请输入消息编号和另存路径".into();
                }
            } else if command == "/history" && self.direct.peer != 0 {
                self.history(client, vault, false).await?;
            } else {
                if matches!(
                    line.trim_start_matches('/')
                        .split_whitespace()
                        .next()
                        .map(str::to_ascii_lowercase)
                        .as_deref(),
                    Some("accept" | "decline")
                ) && self.contacts.is_empty()
                {
                    self.load(client, vault, Tab::Contacts).await?;
                }
                let Some(action) = self.command(&line) else {
                    println!("Use C to list incoming requests. {HELP}");
                    continue;
                };
                if self.execute(client, vault, action.clone()).await? {
                    if action == Action::Logout {
                        println!("Signed out.");
                    } else {
                        println!("Closed. Session saved.");
                    }
                    return Ok(());
                }
                if !self.notice.is_empty() {
                    println!("  {}", self.notice);
                }
                match action {
                    Action::Show(Tab::Me) | Action::Bio(_) => println!(
                        "  {}  |  {}  |  {}",
                        self.name,
                        self.email,
                        display_bio(&self.bio)
                    ),
                    Action::Find(_) => {}
                    Action::Show(Tab::Groups) => {
                        println!("  Groups ({})", self.groups.len());
                        for g in &self.groups {
                            println!("  #{}  {}", g.group_id, g.name);
                        }
                    }
                    Action::Logout | Action::Quit => {}
                    _ => {
                        println!("  Contacts and requests ({})", self.contacts.len());
                        for c in &self.contacts {
                            println!(
                                "  {}  [{:?}]  {}",
                                c.nickname,
                                c.relation,
                                display_bio(&c.bio)
                            );
                        }
                    }
                }
                continue;
            }
            if !self.notice.is_empty() {
                println!("  {}", self.notice);
            } else if self.direct.peer != 0 {
                println!("  Chat #{}", self.direct.peer.abs());
                for row in &self.direct.rows {
                    println!("  #{}  {}", row.sender, row.text);
                }
            }
        }
    }
}
