//! The terminal and line mode share decisions and the same checked transfer state.
use super::{
    home::{Action, Home, Relation, Tab},
    *,
};
use ripple_client_core::{HistoryTicket, SecurityCenter};
use std::collections::{HashSet, VecDeque};

// A short verification code is for the user. Bind UI decisions to both full keys
// so that an incoming refresh cannot substitute a different recipient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    pub id: String,
    source: Vec<u8>,
    target: Vec<u8>,
}

impl Binding {
    fn from_ticket(t: &HistoryTicket) -> Self {
        Self {
            id: t.id.clone(),
            source: t.raw.source_key.clone(),
            target: t.raw.target_key.clone(),
        }
    }

    fn matches(&self, t: &HistoryTicket) -> bool {
        self.id == t.id && self.source == t.raw.source_key && self.target == t.raw.target_key
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Friend(i64, i32, String, bool),
    Join(i64, i32, i32, String, String),
    Login(i32, i64),
    Device(i32, i64, String),
    Ticket(Binding, String, i32, bool, i32, i64),
    Handled(String, bool, Option<i32>),
}

pub(super) fn platform(p: i32) -> &'static str {
    match p {
        1 => "Android",
        2 => "Windows CLI",
        3 => "Windows Desktop",
        4 => "Linux CLI",
        5 => "Linux Desktop",
        6 => "Web",
        _ => "—",
    }
}

impl Item {
    pub fn title(&self) -> String {
        match self {
            Self::Friend(_, id, name, incoming) => format!(
                "{} · #{id} {name}",
                if *incoming {
                    t::incoming()
                } else {
                    t::pending()
                }
            ),
            Self::Join(_, group, id, name, title) => format!(
                "{} · #{id} {name} → #{group} {title}",
                t::group_application()
            ),
            Self::Login(p, _) => format!("{} · {}", t::new_login(), platform(*p)),
            Self::Device(p, _, _) => format!("{} · {}", platform(*p), t::history_request()),
            Self::Ticket(_, _, peer, incoming, state, count) => {
                let text = match state {
                    1 if *incoming => t::history_in(),
                    1 => t::history_wait(),
                    2 => t::history_transfer(),
                    3 => t::history_done(),
                    4 => t::history_declined(),
                    _ => t::history_expired(),
                };
                let count = if matches!(state, 2 | 3) {
                    format!(" · {count}")
                } else {
                    String::new()
                };
                format!("{text}{count} · {}", platform(*peer))
            }
            Self::Handled(title, accepted, _) => format!(
                "{} · {title}",
                if *accepted {
                    t::accepted_label()
                } else {
                    t::declined_label()
                }
            ),
        }
    }

    pub fn needs_action(&self) -> bool {
        matches!(
            self,
            Self::Friend(_, _, _, true) | Self::Join(..) | Self::Ticket(_, _, _, true, 1 | 2, _)
        )
    }

    pub fn mark(&self) -> Option<String> {
        match self {
            Self::Friend(id, _, _, true) => Some(format!("f{id}")),
            Self::Join(id, group, ..) => Some(format!("g{group}/{id}")),
            Self::Login(p, time) => Some(format!("d{p}/{time}")),
            Self::Ticket(binding, _, _, true, 1, _) => Some(format!("i{}", binding.id)),
            Self::Ticket(binding, _, _, false, state, _) if *state >= 3 => {
                Some(format!("r{}", binding.id))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Center {
    pub security: SecurityCenter,
    joins: Vec<Item>,
    seen: HashSet<String>,
    recent: VecDeque<Item>,
    active: Option<HistoryTicket>,
    restored: bool,
}

impl Center {
    pub fn handled(&mut self, label: String, accept: bool, peer: Option<i32>) {
        self.recent.push_front(Item::Handled(label, accept, peer));
        self.recent.truncate(32);
    }

    pub fn sending(&self) -> bool {
        self.active.is_some()
    }

    pub fn running(&self, id: &str) -> bool {
        self.active.as_ref().is_some_and(|t| t.id == id)
    }

    pub fn take_restored(&mut self) -> bool {
        std::mem::take(&mut self.restored)
    }

    fn update(&mut self, next: SecurityCenter) {
        self.restored |= next.tickets.iter().any(|t| {
            t.target == next.platform
                && t.state > 2
                && t.count > 0
                && !self
                    .security
                    .tickets
                    .iter()
                    .any(|p| p.id == t.id && p.state > 2)
        });
        if let Some(previous) = &self.active {
            let binding = Binding::from_ticket(previous);
            self.active = next
                .tickets
                .iter()
                .find(|t| {
                    binding.matches(t)
                        && t.code == previous.code
                        && t.state == 2
                        && t.source == next.platform
                })
                .cloned();
        }
        self.security = next;
    }

    fn ticket(&self, ticket: &HistoryTicket) -> Item {
        let incoming = ticket.source == self.security.platform;
        let peer = if incoming {
            ticket.target
        } else {
            ticket.source
        };
        Item::Ticket(
            Binding::from_ticket(ticket),
            ticket.code.clone(),
            peer,
            incoming,
            ticket.state,
            ticket.count,
        )
    }
}

impl Home {
    pub fn notifications(&self, tab: usize) -> Vec<Item> {
        let security = &self.center.security;
        if tab == 4 {
            return security
                .devices
                .iter()
                .filter(|d| d.platform != security.platform)
                .map(|d| Item::Device(d.platform, d.login_ms, d.id.clone()))
                .collect();
        }
        let mut rows = Vec::new();
        if matches!(tab, 0 | 3) {
            rows.extend(
                security
                    .tickets
                    .iter()
                    .map(|ticket| self.center.ticket(ticket)),
            );
            let login = security
                .devices
                .iter()
                .find(|d| d.platform == security.platform)
                .map(|d| d.login_ms);
            rows.extend(
                security
                    .devices
                    .iter()
                    .filter(|d| {
                        d.platform != security.platform
                            && login.is_some_and(|time| d.login_ms >= time)
                    })
                    .map(|d| Item::Login(d.platform, d.login_ms)),
            );
        }
        if matches!(tab, 0 | 1) {
            rows.extend(
                self.contacts
                    .iter()
                    .filter(|c| c.relation != Relation::Friend)
                    .map(|c| {
                        Item::Friend(
                            c.application,
                            c.id,
                            c.nickname.clone(),
                            c.relation == Relation::Incoming,
                        )
                    }),
            );
        }
        if matches!(tab, 0 | 2) {
            rows.extend(self.center.joins.iter().cloned());
        }
        rows.extend(
            self.center
                .recent
                .iter()
                .filter(|item| match item {
                    Item::Handled(_, _, Some(_)) => matches!(tab, 0 | 1),
                    Item::Handled(_, _, None) => matches!(tab, 0 | 2),
                    _ => false,
                })
                .cloned(),
        );
        rows.sort_by_key(|item| !item.needs_action());
        rows
    }

    pub fn notification_badge(&self) -> String {
        let items = self.notifications(0);
        let count = items
            .iter()
            .filter_map(Item::mark)
            .filter(|id| !self.center.seen.contains(id))
            .count();
        if count > 0 {
            format!(" [{count}]")
        } else if items.iter().any(Item::needs_action) {
            " •".into()
        } else {
            String::new()
        }
    }

    pub fn view_notifications(&mut self, tab: usize) {
        let marks = self
            .notifications(tab)
            .iter()
            .filter_map(Item::mark)
            .collect::<Vec<_>>();
        self.center.seen.extend(marks);
    }

    fn security_result(&mut self, result: Result<SecurityCenter, Status>) -> io::Result<bool> {
        match result {
            Ok(next) => {
                self.center.update(next);
                Ok(true)
            }
            Err(status @ (Status::Io | Status::Timeout | Status::Tls | Status::Protocol)) => {
                Err(connection_error(status))
            }
            Err(status) => {
                self.center.active = None;
                self.notice = if status == Status::RateLimited {
                    t::slow_down()
                } else {
                    t::history_failure()
                }
                .into();
                Ok(false)
            }
        }
    }

    pub async fn refresh_center<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        let result = client.core.security_center().await;
        client.collect_changes();
        if !self.security_result(result)? {
            self.center.security = SecurityCenter::default();
        }
        let mut joins = Vec::new();
        for g in self
            .groups
            .iter()
            .filter(|g| g.owner_id == self.uid && g.pending_count > 0)
        {
            let request = Request::ListJoinApplications(rl::ListJoinApplicationsRequest {
                group_id: g.group_id,
                ..Default::default()
            });
            match client.authorized(vault, request).await? {
                Response::ListJoinApplications(result) => {
                    for a in result.applications {
                        if a.group_id != g.group_id
                            || a.application_id <= 0
                            || a.state() != rl::JoinState::Pending
                        {
                            return Err(unexpected());
                        }
                        let user = a.applicant.ok_or_else(unexpected)?;
                        joins.push(Item::Join(
                            a.application_id,
                            g.group_id,
                            user.user_id,
                            clean(&user.nickname),
                            g.name.clone(),
                        ));
                    }
                }
                Response::Error(e) => self.notice = home::message(&e),
                _ => return Err(unexpected()),
            }
        }
        self.center.joins = joins;
        let valid: HashSet<_> = self
            .notifications(0)
            .iter()
            .filter_map(Item::mark)
            .collect();
        self.center.seen.retain(|key| valid.contains(key));
        Ok(())
    }

    pub async fn advance_history<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
    ) -> io::Result<()> {
        if let Some(ticket) = self.center.active.as_ref() {
            let binding = Binding::from_ticket(ticket);
            let result = client.core.continue_history(ticket).await;
            client.collect_changes();
            if self.security_result(result)? && !self.center.sending() {
                let status = self
                    .center
                    .security
                    .tickets
                    .iter()
                    .find(|t| binding.matches(t));
                self.notice = match status {
                    Some(t) if t.state >= 3 => self.center.ticket(t).title(),
                    _ => t::history_failure().into(),
                };
                client.inbox_dirty = true;
            }
        }
        Ok(())
    }

    pub async fn handle_item<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        item: &Item,
        accept: bool,
    ) -> io::Result<()> {
        self.notice.clear();
        match item {
            Item::Device(p, _, id)
                if accept
                    && self
                        .center
                        .security
                        .devices
                        .iter()
                        .any(|d| d.platform == *p && d.id == *id) =>
            {
                let result = client.core.request_history(*p).await;
                if self.security_result(result)? {
                    self.notice = t::history_wait().into();
                }
            }
            Item::Ticket(binding, code, _, incoming, phase, _)
                if *phase <= 2 && (!accept || *incoming) =>
            {
                let Some(ticket) = self
                    .center
                    .security
                    .tickets
                    .iter()
                    .find(|t| {
                        binding.matches(t) && t.code == *code && t.state == *phase && t.state <= 2
                    })
                    .cloned()
                else {
                    self.notice = t::history_failure().into();
                    return Ok(());
                };
                if self.center.sending() && (accept || !self.center.running(&binding.id)) {
                    self.notice = t::history_transfer().into();
                    return Ok(());
                }
                let result = client.core.review_history(&ticket, accept).await;
                if self.security_result(result)? {
                    self.center.active = accept.then_some(ticket);
                    self.notice = if accept {
                        t::history_transfer()
                    } else {
                        t::history_declined()
                    }
                    .into();
                }
            }
            Item::Friend(application, peer, _, true) => {
                self.execute(
                    client,
                    vault,
                    Action::Decide {
                        peer: *peer,
                        application: *application,
                        accept,
                    },
                )
                .await?;
            }
            Item::Join(application, group, ..) if self.center.joins.contains(item) => {
                let request = Request::DecideJoin(rl::DecideJoinRequest {
                    operation_id: operation(),
                    group_id: *group,
                    application_id: *application,
                    accept: Some(accept),
                });
                match client.authorized(vault, request).await? {
                    Response::DecideJoin(r) => {
                        let result = r.application.ok_or_else(unexpected)?;
                        let expected = if accept {
                            rl::JoinState::Accepted
                        } else {
                            rl::JoinState::Rejected
                        };
                        if result.group_id != *group
                            || result.application_id != *application
                            || result.state() != expected
                        {
                            return Err(unexpected());
                        }
                        self.center.joins.retain(|row| row != item);
                        self.center.handled(item.title(), accept, None);
                    }
                    Response::Error(e) => self.notice = home::message(&e),
                    _ => return Err(unexpected()),
                }
            }
            _ => self.notice = t::history_failure().into(),
        }
        client.collect_changes();
        client.inbox_dirty = true;
        Ok(())
    }

    pub async fn center_command<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        command: &str,
    ) -> io::Result<bool> {
        let parts: Vec<_> = command.split_whitespace().collect();
        let Some(
            verb @ ("/notifications" | "/devices" | "/sync" | "/approve" | "/reject"
            | "/accept-join" | "/decline-join"),
        ) = parts.first().copied()
        else {
            return Ok(false);
        };
        self.load(client, vault, Tab::Contacts).await?;
        self.load(client, vault, Tab::Groups).await?;
        self.refresh_center(client, vault).await?;
        let list = self.notifications(if matches!(verb, "/devices" | "/sync") {
            4
        } else {
            0
        });
        if matches!(verb, "/devices" | "/notifications") {
            println!("  /sync <platform> | /approve <matching code> | /reject <code> | /accept-join <group> <application> | /decline-join <group> <application>");
            for row in &list {
                match row {
                    Item::Device(p, ..) => println!("  Device {p} {}", platform(*p)),
                    Item::Ticket(_, code, .., 1 | 2, _) => {
                        println!("  {}  Code {code}", row.title())
                    }
                    Item::Join(application, group, ..) => {
                        println!("  Join {group} {application}  {}", row.title())
                    }
                    _ => println!("  {}", row.title()),
                }
            }
            if list.is_empty() {
                println!(
                    "  {}",
                    if verb == "/devices" {
                        t::history_none()
                    } else {
                        t::no_notifications()
                    }
                );
            }
            if !self.notice.is_empty() {
                println!("  {}", self.notice);
            }
            return Ok(true);
        }
        let matching: Vec<_> = list
            .iter()
            .filter(|row| match (parts.as_slice(), row) {
                (["/sync", p], Item::Device(id, ..)) => p.parse::<i32>().ok() == Some(*id),
                (
                    ["/approve" | "/reject", rest @ ..],
                    Item::Ticket(_, code, _, incoming, 1 | 2, _),
                ) => {
                    (verb == "/reject" || *incoming)
                        && code.replace(' ', "").eq_ignore_ascii_case(&rest.concat())
                }
                (["/accept-join" | "/decline-join", g, a], Item::Join(application, group, ..)) => {
                    g.parse::<i32>().ok() == Some(*group)
                        && a.parse::<i64>().ok() == Some(*application)
                }
                _ => false,
            })
            .collect();
        if let [item] = matching.as_slice() {
            self.handle_item(
                client,
                vault,
                item,
                matches!(verb, "/sync" | "/approve" | "/accept-join"),
            )
            .await?;
            while self.center.sending() {
                self.advance_history(client).await?;
            }
            if verb == "/sync" {
                if let Some(ticket) = self.center.security.tickets.iter().find(|t| {
                    t.state == 1
                        && t.target == self.center.security.platform
                        && matches!(item, Item::Device(p, ..) if *p == t.source)
                }) {
                    println!("  Code {}", ticket.code);
                }
            }
            if !self.notice.is_empty() {
                println!("  {}", self.notice);
            }
        } else {
            println!("  {}", t::history_failure());
        }
        Ok(true)
    }
}
