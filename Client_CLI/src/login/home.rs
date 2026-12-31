//! Email accounts use the same validated commands in interactive and redirected sessions.
use super::*;
use std::collections::{HashMap, VecDeque};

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
    Gender(String),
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
    pub gender: String,
    pub relation: Relation,
    pub(super) application: i64,
}

impl Contact {
    pub(super) fn parse(uid: i32, c: rl::Contact) -> io::Result<Self> {
        let (other, incoming) = if c.target_id == uid {
            (c.applicant_id, true)
        } else if c.applicant_id == uid {
            (c.target_id, false)
        } else {
            return Err(unexpected());
        };
        let relation = match c.state() {
            rl::ContactState::Pending if incoming => Relation::Incoming,
            rl::ContactState::Pending => Relation::Outgoing,
            rl::ContactState::Accepted => Relation::Friend,
            _ => return Err(unexpected()),
        };
        let user = c.peer.ok_or_else(unexpected)?;
        if (other < 10_000 && (other != 1 || relation != Relation::Friend))
            || other == uid
            || other != user.user_id
            || !ripple_client_core::valid_bio(&user.bio)
            || !ripple_client_core::valid_gender(&user.gender)
            || c.application_id <= 0
        {
            return Err(unexpected());
        }
        Ok(Self {
            id: other,
            bio: user.bio,
            gender: user.gender,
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
    pub gender: String,
    pub contacts: Vec<Contact>,
    pub groups: Vec<rl::Group>,
    pub notice: String,
    pub direct: direct::Thread,
    pub drafts: drafts::Drafts,
    pub activities: std::collections::BTreeMap<i32, (rl::ChatAction, tokio::time::Instant)>,
    pub unread: HashMap<i32, u64>,
    pub previews: HashMap<i32, direct::Preview>,
    pub pending_previews: VecDeque<i32>,
    pub center: center::Center,
}

pub(super) fn public_details(bio: &str, gender: &str) -> String {
    if gender.is_empty() {
        display_bio(bio).to_owned()
    } else {
        format!("{}  ·  {} {}", display_bio(bio), t::gender(), gender)
    }
}

pub(super) fn display_bio(bio: &str) -> &str {
    if bio.is_empty() {
        t::no_bio()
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

pub(super) fn message(error: &rl::Error) -> String {
    match error.code() {
        rl::ErrorCode::NotFound => t::not_found(),
        rl::ErrorCode::AlreadyDecided => t::resolved(),
        rl::ErrorCode::Conflict => t::duplicate(),
        rl::ErrorCode::InvalidArgument => t::bad_request(),
        rl::ErrorCode::RateLimited => t::slow_down(),
        rl::ErrorCode::UnsupportedMethod => t::unsupported(),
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
            gender: String::new(),
            contacts: vec![],
            groups: vec![],
            notice: String::new(),
            direct: Default::default(),
            drafts: Default::default(),
            activities: Default::default(),
            unread: Default::default(),
            previews: Default::default(),
            pending_previews: Default::default(),
            center: Default::default(),
        }
    }

    pub async fn load<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        tab: Tab,
    ) -> io::Result<()> {
        let payload = match tab {
            Tab::Contacts => Request::ListContacts(rl::ListContactsRequest {
                watch_changes: client.watching,
                ..Default::default()
            }),
            Tab::Groups => Request::ListGroups(rl::ListGroupsRequest {
                watch_changes: client.watching,
                ..Default::default()
            }),
            Tab::Me => Request::GetProfile(Default::default()),
        };
        match client.authorized(vault, payload).await? {
            Response::GetProfile(reply) if tab == Tab::Me => {
                let account = reply.account.ok_or_else(unexpected)?;
                if account_id(&account)? != self.uid {
                    return Err(unexpected());
                }
                let profile = account.profile.ok_or_else(unexpected)?;
                self.name = clean(&profile.nickname);
                self.bio = clean(&profile.bio);
                if !ripple_client_core::valid_gender(&profile.gender) {
                    return Err(unexpected());
                }
                self.gender = profile.gender;
                self.email = clean(&account.email);
            }
            Response::ListGroups(reply) if tab == Tab::Groups => {
                let mut groups = reply.groups;
                for group in &mut groups {
                    if group.group_id <= 0 || group.dissolved {
                        return Err(unexpected());
                    }
                    group.name = clean(&group.name);
                }
                self.replace_groups(groups);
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

    pub(super) async fn save_profile<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        patch: rl::UpdateProfileRequest,
    ) -> io::Result<bool> {
        // The same operation and partial patch survive a disconnect until the server resolves it.
        vault.set_profile(self.uid, Some(&patch))?;
        match client.send_profile(vault, self.uid).await? {
            Response::UpdateProfile(reply) => {
                let me = reply.profile.ok_or_else(unexpected)?;
                if me.user_id != self.uid
                    || !ripple_client_core::valid_bio(&me.bio)
                    || !ripple_client_core::valid_gender(&me.gender)
                {
                    return Err(unexpected());
                }
                self.bio = me.bio;
                self.gender = me.gender;
                self.name = clean(&me.nickname);
                self.notice = t::saved().into();
                Ok(true)
            }
            Response::Error(error) => {
                self.notice = message(&error);
                Ok(false)
            }
            _ => Err(unexpected()),
        }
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
            Action::Bio(_) | Action::Gender(_) => {
                let (bio, gender, label) = match action {
                    Action::Bio(value) => (Some(value), None, t::bio_saved()),
                    Action::Gender(value) => (None, Some(value), t::gender_saved()),
                    _ => unreachable!(),
                };
                let patch = rl::UpdateProfileRequest {
                    operation_id: operation(),
                    bio,
                    gender,
                    ..Default::default()
                };
                if self.save_profile(client, vault, patch).await? {
                    self.notice = label.into();
                }
                return Ok(false);
            }
            Action::Find(ref key) | Action::AddEmail(ref key) => {
                let query = ripple_client_core::lookup(key).ok_or_else(unexpected)?;
                let payload = Request::FindUser(rl::FindUserRequest { query: Some(query) });
                let user = match client.authorized(vault, payload).await? {
                    Response::FindUser(reply) => reply.user.ok_or_else(unexpected)?,
                    Response::Error(error) => {
                        self.notice = message(&error);
                        return Ok(false);
                    }
                    _ => return Err(unexpected()),
                };
                if (user.user_id < 10000 && user.user_id != 1)
                    || !ripple_client_core::valid_bio(&user.bio)
                    || !ripple_client_core::valid_gender(&user.gender)
                    || user_id(key).is_some_and(|expected| user.user_id != expected)
                {
                    return Err(unexpected());
                }
                if matches!(action, Action::Find(_)) {
                    self.notice = format!(
                        "#{}  {}  ·  {}",
                        user.user_id,
                        clean(&user.nickname),
                        public_details(&user.bio, &user.gender)
                    );
                    return Ok(false);
                }
                Action::Add(user.user_id)
            }
            other => other,
        };
        let payload = match action {
            Action::Find(_) | Action::AddEmail(_) | Action::Bio(_) | Action::Gender(_) => {
                unreachable!()
            }
            Action::Quit => return Ok(true),
            Action::Show(tab) => {
                self.load(client, vault, tab).await?;
                return Ok(false);
            }
            Action::Logout => Request::Logout(rl::LogoutRequest {}),
            Action::Add(peer) => {
                if peer == self.uid || peer < 10_000 || self.contacts.iter().any(|c| c.id == peer) {
                    self.notice = t::cannot_add().into();
                    return Ok(false);
                }
                Request::RequestContact(rl::RequestContactRequest {
                    target_id: peer,
                    operation_id: operation(),
                })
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
                    self.notice = t::no_request().into();
                    return Ok(false);
                }
                Request::DecideContact(rl::DecideContactRequest {
                    application_id: application,
                    accept: Some(accept),
                    operation_id: operation(),
                })
            }
        };
        match (action.clone(), client.authorized(vault, payload).await?) {
            (Action::Logout, Response::Logout(_)) => {
                vault.clear()?;
                return Ok(true);
            }
            (Action::Add(peer), Response::RequestContact(reply)) => {
                let sent = reply.contact.ok_or_else(unexpected)?;
                if sent.application_id <= 0
                    || sent.applicant_id != self.uid
                    || sent.target_id != peer
                    || sent.state() != rl::ContactState::Pending
                {
                    return Err(unexpected());
                }
                self.notice = t::requested(peer);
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
                    rl::ContactState::Accepted
                } else {
                    rl::ContactState::Rejected
                };
                if c.application_id != application
                    || c.applicant_id != peer
                    || c.target_id != self.uid
                    || c.state() != state
                {
                    return Err(unexpected());
                }
                if let Some(contact) = self.contacts.iter().find(|c| c.id == peer) {
                    self.center.handled(
                        format!("#{peer} {}", contact.nickname),
                        accept,
                        Some(peer),
                    );
                }
                self.notice = if accept {
                    t::accepted(peer)
                } else {
                    t::declined(peer)
                };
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
        let raw = line
            .trim_end_matches(['\r', '\n'])
            .trim_start()
            .trim_start_matches('/');
        if let Some((verb, text)) = raw.split_once(char::is_whitespace) {
            if verb.eq_ignore_ascii_case("gender") {
                return ripple_client_core::valid_gender(text)
                    .then(|| Action::Gender(text.to_owned()));
            }
            if verb.eq_ignore_ascii_case("bio") {
                let bio = text.trim();
                return ripple_client_core::valid_bio(bio).then(|| Action::Bio(bio.to_owned()));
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
            ["clear-gender"] => Some(Action::Gender(String::new())),
            ["clear-bio"] => Some(Action::Bio(String::new())),
            ["find", key] => ripple_client_core::lookup(key).map(|_| Action::Find((*key).into())),
            ["a" | "add", email] if email.contains('@') => {
                ripple_client_core::normalized_email(email).map(Action::AddEmail)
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
            "P Profile | C Contacts | G Groups | /find <id|email> | /add <id|email> | /bio <text> | /clear-bio | /gender <public text> | /clear-gender | accept <user-id> | ",
            "decline <user-id> | /chat <user-id> | /group <group-id> | /draft [text] | /clear-draft | ",
            "/send [text] | /retry | /file <path> | /save <id> <path> | /back | /notifications | /devices | Q Close | L Sign out"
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
            if self.center_command(client, vault, command).await? {
                continue;
            } else if let Some(id) = command.strip_prefix("/chat ").and_then(user_id) {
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
            } else if command == "/retry" && self.direct.peer > 1 {
                if let Some(text) = self.failed_text(client)? {
                    self.send(client, vault, &text).await?;
                } else {
                    self.notice = t::no_failed_text().into();
                }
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
                        println!("{}", t::signed_out());
                    } else {
                        println!("{}", t::closed());
                    }
                    return Ok(());
                }
                if !self.notice.is_empty() {
                    println!("  {}", self.notice);
                }
                match action {
                    Action::Show(Tab::Me) | Action::Bio(_) | Action::Gender(_) => println!(
                        "  {}  |  {}  |  {}  |  性别 {}",
                        self.name,
                        self.email,
                        display_bio(&self.bio),
                        if self.gender.is_empty() {
                            t::unset()
                        } else {
                            &self.gender
                        }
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
                                public_details(&c.bio, &c.gender)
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
                    println!(
                        "  #{}  {}{}",
                        row.sender,
                        row.display(),
                        if row.id < 0 { row.status() } else { "" }
                    );
                }
            }
        }
    }
}
