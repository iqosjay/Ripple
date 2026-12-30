//! Derive the notification list from existing request data. Seen and resolved are independent.
use super::*;
use ripple_client_core::{HistoryTicket, SecurityCenter};

#[path = "center_view.rs"]
mod view;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Friends,
    Groups,
    Security,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Show(Filter),
    Decide(Application, bool),
    Select(usize),
    Request(i32),
    Match,
    Review(bool),
    Dismiss,
}

#[derive(Clone)]
pub(super) struct Row {
    key: String,
    at: i64,
    filter: Filter,
    avatar: Room,
    title: String,
    text: String,
    review: Option<Application>,
    ticket: Option<String>,
    open: Option<Room>,
    pending: bool,
    notify: bool,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) preferences: CenterPreferences,
    pub(super) groups: HashMap<Room, Vec<rl::JoinApplication>>,
    pub(super) handled: Vec<Row>,
    pub(super) unavailable: bool,
    pub(super) busy: bool,
    pub(super) reviewing: Option<Application>,
    pub(super) tray: bool,
    pub(super) missing: HashSet<i64>,
    pub(super) missing_summary: bool,
    pub(super) reset_history: bool,
    pub(super) scroll: f32,
    pub(super) limit: f32,
    pub(super) return_to: Option<Pane>,
    pub(super) devices_from: Option<Pane>,
    security: SecurityCenter,
    active: Option<String>,
    selected: Option<String>,
    checked: bool,
    filter: Filter,
    rows: Vec<Row>,
    links: Vec<String>,
    announced: HashSet<String>,
    pinned: HashSet<String>,
}

fn platform(id: i32) -> &'static str {
    match id {
        1 => "Android",
        2 => "Windows 终端",
        3 => "Windows 桌面版",
        4 => "Linux 终端",
        5 => "Linux 桌面版",
        6 => "Web 浏览器",
        _ => "其他设备",
    }
}

fn progress(t: &HistoryTicket, incoming: bool, exporting: bool) -> String {
    match t.state {
        1 if incoming => "请求同步加密聊天记录".into(),
        1 => "等待对方设备核对安全码".into(),
        2 if incoming && !exporting => format!("等待重新核对安全码 · 已同步 {} 条", t.count),
        2 => format!("正在同步 · 已处理 {} 条消息", t.count),
        3 => format!("同步完成 · 已处理 {} 条消息", t.count),
        4 => "请求已拒绝或取消".into(),
        _ => "请求已失效".into(),
    }
}

impl State {
    pub(super) fn has_hint(&self) -> bool {
        if self.preferences.dismissed {
            return false;
        }
        let state = &self.security;
        let new_login = state
            .devices
            .iter()
            .find(|d| d.platform == state.platform)
            .is_some_and(|me| state.devices.iter().any(|d| d.login_ms < me.login_ms));
        self.missing_summary
            || new_login
                && !state
                    .tickets
                    .iter()
                    .any(|t| t.target == state.platform && t.state == 3)
    }

    pub(super) fn navigate(&mut self, from: Pane, to: Pane) {
        if to == Pane::Devices && from != Pane::Transfer && from != Pane::Devices {
            self.devices_from = matches!(from, Pane::Settings | Pane::Center).then_some(from);
        }
        if to == Pane::Center && !matches!(from, Pane::Transfer | Pane::Devices) {
            self.filter = Filter::All;
            self.pinned.clear();
        }
        if to == Pane::Transfer {
            self.return_to = Some(from);
        } else {
            self.selected = None;
            self.scroll = 0.;
        }
        self.checked = false;
    }

    pub(super) fn lost_verification(&mut self) {
        self.checked = false;
        self.active = None;
        self.unavailable = true;
    }

    pub(super) fn disconnect(&mut self) {
        self.lost_verification();
        self.groups.clear();
        self.handled.clear();
        self.reviewing = None;
        self.pinned.clear();
    }

    pub(super) fn reviewed(&mut self, id: Application, accept: bool) {
        if let Some(row) = self.rows.iter_mut().find(|r| r.review == Some(id)) {
            row.review = None;
            self.pinned.insert(row.key.clone());
            row.pending = false;
            row.notify = false;
            row.text = if accept { "已同意" } else { "已拒绝" }.into();
            if accept && row.avatar > BOT {
                row.open = Some(row.avatar);
            }
            self.handled.push(row.clone());
            if self.handled.len() > 64 {
                self.handled.remove(0);
            }
        }
    }

    fn rebuild(&mut self, home: &Snapshot) {
        let uid = home.uid();
        let mut rows = Vec::new();
        let own_login = self
            .security
            .devices
            .iter()
            .find(|d| d.platform == self.security.platform)
            .map_or(i64::MAX, |d| d.login_ms);
        for contact in &home.contacts {
            let Some(peer) = contact.peer.as_ref().filter(|u| u.user_id > BOT) else {
                continue;
            };
            let incoming = contact.target_id == uid;
            let accepted = contact.state() == rl::ContactState::Accepted;
            if accepted && contact.updated_at < own_login {
                continue;
            }
            let pending = incoming && contact.state() == rl::ContactState::Pending;
            let text = match (accepted, incoming) {
                (true, true) => "已同意好友申请",
                (true, false) => "已通过你的好友申请",
                (false, true) => "请求添加你为好友",
                (false, false) => "等待对方通过好友申请",
            };
            rows.push(Row {
                key: format!("f{}", contact.application_id),
                at: contact.updated_at,
                filter: Filter::Friends,
                avatar: peer.user_id,
                title: home.name(peer.user_id),
                text: text.into(),
                review: pending.then_some(Application::Friend(contact.application_id)),
                ticket: None,
                open: accepted.then_some(peer.user_id),
                pending,
                notify: pending || accepted && !incoming && contact.updated_at >= own_login,
            });
        }
        self.groups.retain(|room, _| {
            home.group(*room)
                .is_some_and(|g| g.owner_id == uid && g.pending_count > 0)
        });
        for (&room, items) in &self.groups {
            for item in items {
                let Some(user) = item.applicant.as_ref() else {
                    continue;
                };
                if item.group_id != -room || item.state() != rl::JoinState::Pending {
                    continue;
                }
                rows.push(Row {
                    key: format!("g{room}-{}", item.application_id),
                    at: item.updated_at,
                    filter: Filter::Groups,
                    avatar: room,
                    title: format!("{}  ·  ID {}", user.nickname, user.user_id),
                    text: format!("申请加入「{}」", home.name(room)),
                    review: Some(Application::Group(room, item.application_id)),
                    ticket: None,
                    open: None,
                    pending: true,
                    notify: true,
                });
            }
        }
        // Do not keep stale contact cards after a removal or membership change.
        self.handled.retain(|row| match row.filter {
            Filter::Friends => home.friend(row.avatar).is_none() && row.open.is_none(),
            Filter::Groups => home.group(row.avatar).is_some_and(|g| g.owner_id == uid),
            _ => false,
        });
        for row in &self.handled {
            rows.retain(|r| r.key != row.key);
            rows.push(row.clone());
        }
        for device in &self.security.devices {
            if device.platform == self.security.platform || device.login_ms < own_login {
                continue;
            }
            rows.push(Row {
                key: format!("d{}", device.id),
                at: device.login_ms,
                filter: Filter::Security,
                avatar: 0,
                title: "新设备登录".into(),
                text: platform(device.platform).into(),
                review: None,
                ticket: None,
                open: None,
                pending: false,
                notify: true,
            });
        }
        for ticket in &self.security.tickets {
            let incoming = ticket.source == self.security.platform;
            let other = if incoming {
                ticket.target
            } else {
                ticket.source
            };
            let pending = incoming
                && matches!(ticket.state, 1 | 2)
                && self.active.as_ref() != Some(&ticket.id);
            rows.push(Row {
                key: format!("t{}-{}", ticket.id, ticket.state),
                at: ticket.created_ms,
                filter: Filter::Security,
                avatar: 0,
                title: platform(other).into(),
                text: progress(ticket, incoming, self.active.as_ref() == Some(&ticket.id)),
                review: None,
                ticket: Some(ticket.id.clone()),
                open: None,
                pending,
                notify: pending || !incoming && matches!(ticket.state, 3..=5),
            });
        }
        let at_top = |row: &Row| row.pending || self.pinned.contains(&row.key);
        rows.sort_by(|a, b| {
            at_top(b)
                .cmp(&at_top(a))
                .then(b.at.cmp(&a.at))
                .then(a.key.cmp(&b.key))
        });
        self.rows = rows;
    }

    fn selected(&self) -> Option<&HistoryTicket> {
        let id = self.selected.as_ref()?;
        self.security.tickets.iter().find(|t| &t.id == id)
    }

    fn unseen(&self, row: &Row) -> bool {
        row.notify && self.preferences.viewed.binary_search(&row.key).is_err()
    }

    fn viewed(&mut self, pane: Pane) -> bool {
        let keys: Vec<_> = self
            .rows
            .iter()
            .filter(|row| {
                let visible = match pane {
                    Pane::Center => self.filter == Filter::All || self.filter == row.filter,
                    Pane::Devices => row.filter == Filter::Security && row.ticket.is_none(),
                    Pane::Transfer => row.ticket.is_some() && self.selected == row.ticket,
                    _ => false,
                };
                visible && self.unseen(row)
            })
            .map(|row| row.key.clone())
            .collect();
        if keys.is_empty() {
            return false;
        }
        if self.preferences.viewed.len() > 16_384 {
            let current: HashSet<_> = self.rows.iter().map(|row| &row.key).collect();
            self.preferences.viewed.retain(|key| current.contains(key));
        }
        self.preferences.viewed.extend(keys);
        self.preferences.viewed.sort_unstable();
        true
    }
}

impl App {
    fn save_center(&self) {
        self.bridge.send(UserAction::CenterPreferences(
            self.home.uid(),
            self.center.preferences.clone(),
        ));
    }

    pub(super) fn update_center(&mut self) {
        self.center.rebuild(&self.home);
        if matches!(self.pane, Pane::Center | Pane::Transfer | Pane::Devices)
            && self.active()
            && self.ringing().is_none()
            && self.center.viewed(self.pane)
        {
            self.save_center();
        }
        let keys: HashSet<_> = self
            .center
            .rows
            .iter()
            .filter(|row| self.center.unseen(row))
            .map(|row| row.key.clone())
            .collect();
        let fresh = !keys.is_subset(&self.center.announced);
        self.center.announced = keys;
        if fresh && self.online && self.ringing().is_none() && !self.settings.silent {
            if self.active() {
                self.notice("收到新通知，请前往通知中心查看。");
            } else if self.tray_ok {
                self.notification = 0;
                self.center.tray = true;
                tray(
                    self.hwnd,
                    NIM_MODIFY,
                    Some(("涟音 Ripple", "收到新通知，点击查看。")),
                );
            }
        }
    }

    pub(super) fn security_update(&mut self, state: SecurityCenter, active: Option<String>) {
        let matches = self.center.selected().is_some_and(|old| {
            state.tickets.iter().any(|t| {
                t.id == old.id
                    && t.source == old.source
                    && t.target == old.target
                    && t.raw.source_key == old.raw.source_key
                    && t.raw.target_key == old.raw.target_key
                    && t.raw.ticket == old.raw.ticket
                    && t.state == old.state
                    && t.code == old.code
                    && !t.code.is_empty()
            })
        });
        self.center.checked &= matches;
        self.center.security = state;
        self.center.active = active;
        self.center.unavailable = false;
        self.update_center();
    }

    pub(super) fn show_requested_transfer(&mut self) {
        if self.pane == Pane::Devices {
            let state = &self.center.security;
            if let Some(ticket) = state
                .tickets
                .iter()
                .filter(|t| t.target == state.platform && matches!(t.state, 1 | 2))
                .max_by_key(|t| t.created_ms)
            {
                self.center.selected = Some(ticket.id.clone());
                self.panel(Pane::Transfer);
            }
        }
    }

    pub(super) fn center_action(&mut self, command: Control) {
        match command {
            Control::Show(filter) => {
                self.center.filter = filter;
                self.center.scroll = 0.;
                self.update_center();
            }
            Control::Dismiss => {
                self.center.preferences.dismissed = true;
                self.save_center();
            }
            Control::Decide(id, accept)
                if self.online
                    && self.pane == Pane::Center
                    && self.center.reviewing.is_none()
                    && self.center.rows.iter().any(|r| r.review == Some(id)) =>
            {
                self.center.reviewing = Some(id);
                self.bridge.send(match id {
                    Application::Friend(id) => {
                        UserAction::Contact(Method::DecideContact as i32, id, accept)
                    }
                    Application::Group(room, id) => UserAction::DecideGroup(room, id, accept),
                });
            }
            Control::Select(index) => {
                if let Some(id) = self.center.links.get(index) {
                    self.center.selected = Some(id.clone());
                    self.panel(Pane::Transfer);
                }
            }
            _ if !self.online || self.center.unavailable => self.notice("请先刷新连接和设备列表。"),
            _ if self.center.busy => {}
            Control::Request(id)
                if self.pane == Pane::Devices
                    && id != self.center.security.platform
                    && self
                        .center
                        .security
                        .devices
                        .iter()
                        .any(|d| d.platform == id) =>
            {
                self.center.busy = true;
                self.bridge.send(UserAction::HistoryRequest(id));
            }
            Control::Match if self.pane == Pane::Transfer => {
                self.center.checked = !self.center.checked
            }
            Control::Review(approve) if self.pane == Pane::Transfer => {
                let Some(ticket) = self.center.selected().cloned() else {
                    return;
                };
                if !matches!(ticket.state, 1 | 2)
                    || self
                        .center
                        .active
                        .as_ref()
                        .is_some_and(|id| *id != ticket.id)
                    || approve
                        && (!self.center.checked
                            || ticket.source != self.center.security.platform
                            || ticket.code.is_empty()
                            || self.center.active.is_some())
                {
                    return;
                }
                self.center.checked = false;
                self.center.busy = true;
                self.bridge
                    .send(UserAction::HistoryReview(Box::new(ticket), approve));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_applications_stay_actionable_and_group_badges_do_not_double_count() {
        let mut state = State::default();
        let mut home = Snapshot {
            me: Some(rl::User {
                user_id: 10001,
                ..Default::default()
            }),
            ..Default::default()
        };
        for (id, incoming) in [(10002, true), (10003, false)] {
            let peer = rl::User {
                user_id: id,
                nickname: format!("peer-{id}"),
                ..Default::default()
            };
            home.contacts.push(rl::Contact {
                applicant_id: if incoming { id } else { home.uid() },
                target_id: if incoming { home.uid() } else { id },
                peer: Some(peer),
                application_id: id.into(),
                state: rl::ContactState::Pending as i32,
                ..Default::default()
            });
        }
        home.groups.push(rl::Group {
            group_id: 10,
            owner_id: home.uid(),
            pending_count: 1,
            ..Default::default()
        });
        state.groups.insert(
            -10,
            vec![rl::JoinApplication {
                applicant: Some(rl::User {
                    user_id: 10004,
                    ..Default::default()
                }),
                group_id: 10,
                application_id: 31,
                state: rl::JoinState::Pending as i32,
                ..Default::default()
            }],
        );
        state.rebuild(&home);
        assert_eq!(home.unread(-10), 0);
        assert_eq!(state.rows.len(), 3);
        assert_eq!(state.rows.iter().filter(|r| state.unseen(r)).count(), 2);
        state.filter = Filter::Friends;
        assert!(state.viewed(Pane::Center));
        assert_eq!(state.rows.iter().filter(|r| state.unseen(r)).count(), 1);
        state.filter = Filter::All;
        assert!(state.viewed(Pane::Center));
        assert!(!state.viewed(Pane::Center));
        assert_eq!(state.rows.iter().filter(|r| r.pending).count(), 2);
        state.reviewed(Application::Group(-10, 31), false);
        home.groups[0].pending_count = 0;
        state.rebuild(&home);
        assert_eq!(state.rows.iter().filter(|r| r.pending).count(), 1);
        assert!(state.rows.iter().any(|r| r.text == "已拒绝"));
        home.groups[0].owner_id = 10002;
        state.rebuild(&home);
        assert!(state.rows.iter().all(|r| r.filter != Filter::Groups));
    }
}
