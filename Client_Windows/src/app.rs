use crate::{canvas::*, media, model::*, native::*, storage::Settings, worker::Bridge};
use ripple_client_core::{
    operation,
    rl::{self, Method},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use zeroize::Zeroizing;
#[path = "bubble.rs"]
mod bubble;
#[path = "center.rs"]
mod center;
#[path = "feedback.rs"]
mod feedback;
#[path = "emoji/picker.rs"]
mod picker;
#[path = "view.rs"]
mod view;
use bubble::Bubbles;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Chats,
    People,
    Archive,
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Pane {
    None,
    Settings,
    Profile,
    Add,
    Create,
    Join,
    Detail,
    Manage,
    Remark,
    Center,
    Devices,
    Transfer,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Mode(Option<Verification>),
    Login,
    Code,
    Nav(Tab),
    Center(center::Control),
    Panel(Pane),
    Open(Room),
    Back,
    Send,
    Retry(usize),
    Attach,
    Emoji,
    Emote(usize, usize),
    Category(usize),
    Variants(usize),
    EmojiPage(i32),
    EmojiBackground,
    Older,
    New,
    Message(i64),
    Seek(i64),
    Dial(Room, bool),
    Answer([u8; 16]),
    HangUp([u8; 16]),
    More,
    Pin,
    Mute,
    Archive,
    Hide,
    Clear,
    Leave,
    Find,
    Request,
    Decide(bool),
    Join,
    Create,
    Photo,
    Nickname,
    SaveRemark,
    RenameGroup,
    GroupPhoto,
    ToggleApproval,
    ReviewGroup,
    Theme,
    Silent,
    Previews,
    Tray,
    Purge,
    Logout,
    Sync,
    Portrait(Room),
    PreviewDraft,
    RemoveMedia,
    Latest,
    Link,
    License,
    CopyId(Room),
}
struct Pending {
    send: SendItem,
    failed: bool,
    state: rl::SendState,
    restored_file: bool,
}
pub struct App {
    pub hwnd: HWND,
    pub scale: f32,
    canvas: Option<Canvas>,
    w: f32,
    h: f32,
    p: Palette,
    input: Inputs,
    bridge: Bridge,
    settings: Settings,
    pub tray_ok: bool,
    notification: Room,
    loading: bool,
    verification: Option<Verification>,
    busy: bool,
    online: bool,
    call: Option<CallInfo>,
    focus_before_ring: Option<usize>,
    challenges: HashMap<Verification, EmailChallenge>,
    info: Option<(&'static str, Instant)>,
    home: Snapshot,
    feedback: feedback::Feedback,
    center: center::State,
    tab: Tab,
    pane: Pane,
    room: Room,
    found: Option<rl::User>,
    members: Vec<rl::GroupMember>,
    hits: Vec<(Rect, Action)>,
    hover: Option<Action>,
    column: f32,
    pub resizing: bool,
    scroll: f32,
    max_scroll: f32,
    offset: f32,
    max_offset: f32,
    positions: HashMap<Room, f32>,
    history: Vec<rl::ChatMessage>,
    cursor: Vec<u8>,
    reading: HashSet<i64>,
    older: bool,
    edits: HashMap<Room, String>,
    media: HashMap<Room, Attachment>,
    pending: Vec<Pending>,
    preview: Option<(i32, f32)>,
    preview_id: usize,
    player: Option<crate::player::Player>,
    bubbles: Bubbles,
    emoji: bool,
    picker: picker::Picker,
    avatars: HashMap<Room, (Vec<u8>, Photo)>,
    large: Option<Photo>,
}
impl App {
    pub fn new(h: HWND, scale: f32) -> Option<Self> {
        let mut input = Inputs::create(h)?;
        let dark = dark_system();
        let p = Palette::from_dark(dark);
        dark_titlebar(h, dark);
        input.configure(scale, p);
        let bridge = Bridge::start(h as isize);
        let mut state = Self::state(h, scale, p, input, bridge);
        state.tray_ok = tray(h, NIM_ADD, None);
        Some(state)
    }
    fn state(h: HWND, scale: f32, p: Palette, input: Inputs, bridge: Bridge) -> Self {
        Self {
            hwnd: h,
            canvas: None,
            scale,
            w: 0.,
            h: 0.,
            p,
            input,
            bridge,
            settings: Settings::default(),
            tray_ok: false,
            notification: 0,
            loading: true,
            verification: None,
            busy: false,
            online: false,
            call: None,
            focus_before_ring: None,
            challenges: HashMap::new(),
            info: None,
            home: Snapshot::default(),
            feedback: feedback::Feedback::default(),
            center: Default::default(),
            tab: Tab::Chats,
            pane: Pane::None,
            room: 0,
            found: None,
            members: vec![],
            hits: vec![],
            hover: None,
            column: 318.,
            resizing: false,
            scroll: 0.,
            max_scroll: 0.,
            offset: 0.,
            max_offset: 0.,
            positions: HashMap::new(),
            history: vec![],
            cursor: vec![],
            reading: HashSet::new(),
            older: false,
            edits: HashMap::new(),
            media: HashMap::new(),
            pending: vec![],
            preview: None,
            preview_id: 0,
            player: None,
            bubbles: Bubbles::default(),
            emoji: false,
            picker: Default::default(),
            avatars: HashMap::new(),
            large: None,
        }
    }
    pub fn configure(&mut self) {
        let dark = match self.settings.theme {
            1 => false,
            2 => true,
            _ => dark_system(),
        };
        self.p = Palette::from_dark(dark);
        dark_titlebar(self.hwnd, dark);
        self.input.configure(self.scale, self.p);
        self.canvas = None;
        invalidate(self.hwnd)
    }
    pub fn resize(&mut self) {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut r);
        }
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        self.w = r.right as f32 / self.scale;
        self.h = r.bottom as f32 / self.scale;
        if self.canvas.as_ref().is_some_and(|c| {
            c.resize(r.right as _, r.bottom as _, self.scale * 96.)
                .is_err()
        }) {
            self.canvas = None
        }
        invalidate(self.hwnd)
    }
    pub fn draw(&mut self) {
        if self.w <= 0. || self.h <= 0. {
            return;
        }
        let canvas = match self.canvas.take() {
            Some(c) => c,
            None => {
                let Ok(c) = Canvas::new(
                    self.hwnd as _,
                    96. * self.scale,
                    (self.w * self.scale).round() as _,
                    (self.h * self.scale).round() as _,
                ) else {
                    return;
                };
                for (&id, (_, image)) in &self.avatars {
                    c.upload(id, image)
                }
                if let Some(photo) = &self.large {
                    c.upload(PREVIEW, photo)
                }
                self.bubbles.restore(&c);
                c
            }
        };
        canvas.begin(self.p.bg);
        self.hits.clear();
        self.paint(&canvas);
        self.input.apply(self.scale);
        if canvas.end().is_ok() {
            self.canvas = Some(canvas)
        } else {
            invalidate(self.hwnd)
        }
    }
    fn stop_player(&mut self) {
        self.stop_voice();
        // Ignore a slow download if the user has since left or selected another clip.
        self.preview_id = self.preview_id.wrapping_add(1);
        self.player = None;
    }
    pub fn player_failed(&mut self, id: usize) {
        if self.preview_id == id {
            self.stop_player();
            self.notice("无法启动内置播放器，请检查 WebView2 运行时。");
        }
    }
    pub fn close(&mut self, force: bool) {
        self.stop_typing();
        self.stop_player();
        self.reset_bubbles();
        if !force && self.tray_ok && !self.settings.close_exits {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            return;
        }
        self.capture();
        self.bridge.send(UserAction::Quit);
        tray(self.hwnd, NIM_DELETE, None);
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
    pub fn on_tray(&mut self, msg: u32) {
        match msg {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => front(self.hwnd),
            NIN_BALLOONUSERCLICK => {
                front(self.hwnd);
                if self.center.tray && self.home.uid() > 0 && self.ringing().is_none() {
                    self.center.tray = false;
                    self.panel(Pane::Center);
                } else if self.notification != 0 && self.ringing().is_none() {
                    self.open(self.notification)
                }
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => match menu(
                self.hwnd,
                &[
                    (1, "打开涟音"),
                    (
                        2,
                        if self.settings.silent {
                            "启用通知"
                        } else {
                            "暂停通知"
                        },
                    ),
                    (0, ""),
                    (3, "退出涟音"),
                ],
            ) {
                1 => front(self.hwnd),
                2 => self.action(Action::Silent),
                3 => self.close(true),
                _ => {}
            },
            _ => {}
        }
    }
    pub fn notice(&mut self, msg: &'static str) {
        self.info = Some((msg, Instant::now() + Duration::from_secs(4)));
        unsafe {
            SetTimer(self.hwnd, 7, 800, None);
        }
        invalidate(self.hwnd)
    }
    pub fn timer(&mut self) {
        let now = Instant::now();
        if self.info.is_some_and(|(_, end)| end <= now) {
            self.info = None
        }
        if self.challenges.values().all(|v| v.resend_at <= now) && self.info.is_none() {
            unsafe {
                KillTimer(self.hwnd, 7);
            }
        }
        invalidate(self.hwnd)
    }
    fn active(&self) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        unsafe {
            GetForegroundWindow() == self.hwnd
                && IsIconic(self.hwnd) == 0
                && IsWindowVisible(self.hwnd) != 0
        }
    }
    fn ringing(&self) -> Option<CallInfo> {
        self.call.filter(|call| !call.accepted)
    }

    fn call_changed(&mut self, call: Option<CallInfo>) {
        let was_ringing = self.ringing().is_some();
        if call.is_some() {
            self.stop_player();
            self.cancel_thumbnail();
        }
        self.call = call;
        self.hits.clear();
        self.hover = None;
        if let Some(ring) = self.ringing() {
            if !was_ringing {
                self.focus_before_ring = self.input.focused();
            }
            if !ring.outgoing && !self.active() && !self.settings.silent {
                self.notification = 0;
                let name = if self.settings.preview {
                    self.home.name(ring.peer)
                } else {
                    "涟音 Ripple".to_owned()
                };
                let kind = if ring.video {
                    "视频来电"
                } else {
                    "语音来电"
                };
                if !self.tray_ok || !tray(self.hwnd, NIM_MODIFY, Some((&name, kind))) {
                    front(self.hwnd);
                }
            }
        } else if was_ringing {
            if let Some(focus) = self.focus_before_ring.take() {
                self.input.focus(focus);
            }
        }
    }

    pub fn foreground(&mut self) {
        if self.home.uid() != 0 {
            self.bridge.send(UserAction::Sync);
        }
    }
    pub fn events(&mut self) {
        while let Ok(event) = self.bridge.events.try_recv() {
            match event {
                Event::ChatAction(peer, action, expiry)
                    if self.online && (peer == BOT || self.home.friend(peer).is_some()) =>
                {
                    self.feedback.receive(peer, action, expiry);
                    self.start_feedback_timer();
                }
                Event::Call(call) => self.call_changed(call),
                Event::RemarkSaved(peer, value) => {
                    if self.room == peer
                        && self.pane == Pane::Remark
                        && self.input.text(FIRST).trim() == value
                    {
                        self.panel(Pane::Detail);
                    }
                    self.notice(if value.is_empty() {
                        "备注已清除。"
                    } else {
                        "备注已保存。"
                    });
                }
                Event::Settings(s) => {
                    self.settings = s;
                    self.configure()
                }
                Event::Failure(msg) => {
                    self.loading = false;
                    self.busy = true;
                    self.notice(msg);
                    unsafe {
                        MessageBoxW(
                            self.hwnd,
                            wide(msg).as_ptr(),
                            wide("Ripple").as_ptr(),
                            MB_ICONERROR,
                        );
                    }
                }
                Event::Login => {
                    self.center = Default::default();
                    self.feedback = Default::default();
                    self.stop_player();
                    self.reset_bubbles();
                    self.call = None;
                    self.focus_before_ring = None;
                    self.home = Default::default();
                    self.loading = false;
                    self.verification = None;
                    self.challenges.clear();
                    self.busy = false;
                    self.online = false;
                    self.room = 0;
                    self.notification = 0;
                    self.tab = Tab::Chats;
                    self.pane = Pane::None;
                    self.preview = None;
                    self.large = None;
                    self.avatars.clear();
                    self.canvas = None;
                    self.positions.clear();
                    self.media.clear();
                    self.edits.clear();
                    self.history.clear();
                    self.pending.clear();
                    self.found = None;
                    self.members.clear();
                    for i in MAIL..=GENDER {
                        self.input.set(i, "")
                    }
                    self.input.focus(MAIL);
                }
                Event::Ready => {
                    self.busy = false;
                    self.older = false
                }
                Event::Info(msg) => self.notice(msg),
                Event::CenterPreferences(preferences) => self.center.preferences = preferences,
                Event::Security(state, active) => self.security_update(state, active),
                Event::SecurityUnavailable => self.center.lost_verification(),
                Event::HistoryReady => self.center.busy = false,
                Event::HistoryRequested => self.show_requested_transfer(),
                Event::HistoryRestored => {
                    self.center.reset_history = self.room > BOT;
                }
                Event::Missing(r, issues) if r == self.room => {
                    for (id, missing) in issues {
                        if missing {
                            self.center.missing.insert(id);
                        } else {
                            self.center.missing.remove(&id);
                        }
                    }
                }
                Event::MissingSummary(missing) => self.center.missing_summary = missing,
                Event::Reviewed(id, accept) => self.center.reviewed(id, accept),
                Event::ReviewReady => self.center.reviewing = None,
                Event::GroupRequests(r, items) => {
                    self.center.groups.insert(r, items);
                    self.update_center();
                }
                Event::Applications(r, items) if r == self.room && self.pane == Pane::Manage => {
                    if items.is_empty() {
                        self.notice("暂无待审批的入群申请。");
                    } else {
                        let lines: Vec<_> = items
                            .iter()
                            .filter_map(|a| {
                                a.applicant.as_ref().map(|u| {
                                    (
                                        a.application_id,
                                        format!(
                                            "{}  @{}",
                                            u.nickname.replace('&', "&&"),
                                            u.user_id
                                        ),
                                    )
                                })
                            })
                            .collect();
                        let options: Vec<_> = lines
                            .iter()
                            .enumerate()
                            .map(|(i, (_, name))| ((i + 1) as i32, name.as_str()))
                            .collect();
                        let index = menu(self.hwnd, &options);
                        if index > 0 {
                            if let Some((id, name)) = lines.get(index as usize - 1) {
                                let label = format!("同意 {name} 加入");
                                let decision = menu(self.hwnd, &[(1, &label), (2, "拒绝申请")]);
                                if matches!(decision, 1 | 2) {
                                    self.bridge
                                        .send(UserAction::DecideGroup(r, *id, decision == 1))
                                }
                            }
                        }
                    }
                }
                Event::Online(value) => {
                    // A read report queued while offline may not have reached the server.
                    if value && !self.online {
                        self.reading.clear();
                        self.bubbles.retry_failed();
                    } else if !value {
                        self.center.disconnect();
                        self.feedback = Default::default();
                        self.cancel_thumbnail();
                    }
                    self.online = value;
                }
                Event::Code(challenge) => {
                    self.challenges.insert(challenge.purpose, challenge);
                    self.input.set(CODE, "");
                    if self.challenge().is_none() {
                        self.notice("邮箱已更改，请为当前邮箱获取验证码。");
                        self.input.focus(MAIL);
                    } else {
                        self.notice(if self.verification == Some(Verification::Reset) {
                            "如果该邮箱已注册，请查收重设验证码。"
                        } else {
                            "验证码已发送，请查收邮件。"
                        });
                        self.input.focus(CODE);
                    }
                }
                Event::PasswordReset(email) => {
                    self.challenges.clear();
                    self.set_verification(None);
                    self.input.set(MAIL, &email);
                    self.input.focus(PASS);
                    self.notice("密码已重设，请使用新密码登录。");
                }
                Event::ProfilesInvalidated => {
                    self.center.groups.clear();
                    self.center.handled.clear();
                    self.update_center();
                    self.found = None;
                    self.members.clear();
                    self.avatars.clear();
                    self.canvas = None;
                    if self
                        .preview
                        .is_some_and(|(id, _)| id != PREVIEW && id != BRAND)
                    {
                        self.preview = None;
                    }
                    if self.pane == Pane::Remark {
                        self.panel(Pane::None);
                    }
                }
                Event::ProfilesChanged(revisions) => {
                    let stale =
                        |u: &rl::User| revisions.get(&u.user_id).is_some_and(|&r| r > u.revision);
                    if self.found.as_ref().is_some_and(stale) {
                        self.found = None;
                    }
                    self.members.retain(|m| !m.user.as_ref().is_some_and(stale));
                }
                Event::ProfileSaved(edit) if self.home.uid() == edit.owner => {
                    // Preserve edits typed while this operation was in flight.
                    if self.pane == Pane::Profile {
                        if let Some(current) = &self.home.me {
                            for (field, submitted, saved) in [
                                (FIRST, edit.nickname, &current.nickname),
                                (SECOND, edit.bio, &current.bio),
                                (GENDER, edit.gender, &current.gender),
                            ] {
                                if submitted.is_some_and(|value| self.input.text(field) == value) {
                                    self.input.set(field, saved);
                                }
                            }
                        }
                    }
                    self.notice("个人资料已更新。");
                }
                Event::Home(new) => {
                    let first = self.home.uid() == 0;
                    let old = self.home.draft(self.room);
                    // Refresh an untouched editor after a remote edit, preserving any local typing.
                    if self.pane == Pane::Remark
                        && self.input.text(FIRST) == self.home.remark(self.room)
                        && self.home.remark(self.room) != new.remark(self.room)
                    {
                        self.input.set(FIRST, new.remark(self.room));
                    }
                    if self.pane == Pane::Profile {
                        if let (Some(old), Some(fresh)) = (&self.home.me, &new.me) {
                            for (field, before, after) in [
                                (FIRST, &old.nickname, &fresh.nickname),
                                (SECOND, &old.bio, &fresh.bio),
                                (GENDER, &old.gender, &fresh.gender),
                            ] {
                                if before != after && self.input.text(field) == *before {
                                    self.input.set(field, after);
                                }
                            }
                        }
                    }
                    let refresh_center = first
                        || self.home.contacts != new.contacts
                        || self.home.groups != new.groups;
                    self.home = *new;
                    if refresh_center {
                        self.update_center();
                    }
                    self.feedback.retain_contacts(&self.home);
                    self.loading = false;
                    if first {
                        self.set_verification(None);
                        self.challenges.clear();
                    }
                    self.edits.retain(|&r, v| self.home.draft(r) != *v);
                    let new = self.home.draft(self.room);
                    if self.room != 0
                        && old != new
                        && !self.edits.contains_key(&self.room)
                        && self.input.text(CHAT) == old
                    {
                        self.input.set(CHAT, &new)
                    }
                    // Keep the last visible photo until its replacement has decoded.
                    let visible: HashSet<_> =
                        self.home.visible_avatars().map(|(id, _)| id).collect();
                    let removed: Vec<_> = self
                        .avatars
                        .keys()
                        .copied()
                        .filter(|id| !visible.contains(id))
                        .collect();
                    for id in removed {
                        self.remove_avatar(id);
                    }
                }
                Event::Found(query, user)
                    if self.pane == Pane::Add && self.input.text(FIRST).trim() == query =>
                {
                    self.found = Some(user);
                }
                Event::Open(r) => self.open(r),
                Event::History(r, page, earlier) if r == self.room => {
                    let mut rows = page.messages;
                    let mut cursor = page.page.map(|p| p.next_cursor).unwrap_or_default();
                    if !earlier && std::mem::take(&mut self.center.reset_history) {
                        // Keep the last page on screen until its decrypted replacement arrives.
                        self.reset_bubbles();
                        self.older = false;
                    } else if earlier {
                        self.older = false;
                        let top = self.history.first().map_or(i64::MAX, message_id);
                        rows.retain(|m| message_id(m) < top);
                        rows.append(&mut self.history);
                    } else if let Some(first) = rows.first() {
                        let cutoff = message_id(first);
                        if self.history.len() > 64
                            && self.history.iter().any(|m| message_id(m) == cutoff)
                        {
                            self.history.retain(|m| message_id(m) < cutoff);
                            self.history.append(&mut rows);
                            rows = std::mem::take(&mut self.history);
                            cursor = std::mem::take(&mut self.cursor)
                        }
                    }
                    self.pending.retain(|p| {
                        p.send.room != r
                            || !rows.iter().any(|m| {
                                m.sender_id == self.home.uid() && m.client_message_id == p.send.op
                            })
                    });
                    self.cursor = cursor;
                    self.history = rows;
                    if !self.center.missing.is_empty() {
                        self.center.missing = self
                            .history
                            .iter()
                            .map(message_id)
                            .filter(|id| self.center.missing.contains(id))
                            .collect();
                    }
                    self.prune_bubbles();
                }
                Event::Members(r, items) if r == self.room => self.members = items,
                Event::Avatar(id, version, photo) => {
                    if self.home.avatar_version(id) != Some(&version) {
                        continue;
                    }
                    if let Some(c) = self.canvas.as_ref() {
                        c.upload(id, &photo)
                    }
                    self.avatars.insert(id, (version, photo));
                }
                Event::AvatarUnavailable(id, version)
                    if self.home.avatar_version(id) == Some(&version) =>
                {
                    self.remove_avatar(id);
                }
                Event::Preview(id, media::Preview::Play(clip)) if self.preview_id == id => {
                    if self.call.is_some() {
                        self.stop_player();
                        self.notice("请在通话结束后播放音视频。");
                    } else if self.bubbles.voice.is_some() {
                        self.load_inline(id, clip);
                    } else {
                        match crate::player::Player::open(clip, self.hwnd, id) {
                            Ok(handle) => self.player = Some(handle),
                            Err(_) => self.player_failed(id),
                        }
                    }
                }
                Event::PreviewFailed(id) if self.preview_id == id => {
                    self.stop_player();
                    self.notice("无法预览此附件，请检查连接或文件格式。");
                }
                Event::Voice(id, status) if self.preview_id == id => self.playback(status),
                Event::Poster(id, clip) if self.bubbles.pending(id) => self.load_inline(id, clip),
                Event::Thumbnail(id, photo) => self.bubbles.finish(id, photo, self.canvas.as_ref()),
                Event::DecoderFailed(generation) => self.decoder_failed(generation),
                Event::Preview(id, media::Preview::Image(photo)) if self.preview_id == id => {
                    self.preview = Some((PREVIEW, photo.width as f32 / photo.height as f32));
                    if let Some(c) = self.canvas.as_ref() {
                        c.upload(PREVIEW, &photo)
                    }
                    self.large = Some(photo)
                }
                Event::Removed(room, ids) if self.room == room => {
                    self.history
                        .retain(|m| ids.binary_search(&message_id(m)).is_err());
                    self.prune_bubbles();
                }
                Event::Delivery(room, entry) => {
                    if room == self.room
                        && self.history.iter().any(|m| {
                            m.sender_id == self.home.uid() && m.client_message_id == entry.operation
                        })
                    {
                        self.pending.retain(|p| p.send.op != entry.operation);
                        continue;
                    }
                    let failed = entry.state == rl::SendState::Failed;
                    if let Some(item) = self
                        .pending
                        .iter_mut()
                        .find(|p| p.send.op == entry.operation)
                    {
                        item.state = entry.state;
                        item.failed = failed;
                    } else {
                        let (text, restored_file) = match entry.body.content {
                            Some(rl::message_body::Content::Text(t)) => (t.text, false),
                            _ => ("附件".into(), true),
                        };
                        self.pending.push(Pending {
                            send: SendItem {
                                room,
                                op: entry.operation,
                                text,
                                media: None,
                            },
                            failed,
                            state: entry.state,
                            restored_file,
                        });
                    }
                }
                Event::Sent(op, ok) => {
                    if ok {
                        self.pending.retain(|p| p.send.op != op)
                    } else if let Some(v) = self.pending.iter_mut().find(|p| p.send.op == op) {
                        v.failed = true
                    }
                }
                Event::Notice(r, title, body)
                    if !(self.settings.silent
                        || self.ringing().is_some()
                        || self.active()
                            && self.room == r
                            && self.offset < 1.
                            && self.pane == Pane::None) =>
                {
                    self.notification = r;
                    self.center.tray = false;
                    tray(
                        self.hwnd,
                        NIM_MODIFY,
                        Some(if self.settings.preview {
                            (&title, &body)
                        } else {
                            ("涟音 Ripple", "收到一条新消息")
                        }),
                    );
                }
                _ => {}
            }
        }
        invalidate(self.hwnd)
    }
    fn remove_avatar(&mut self, id: Room) {
        self.avatars.remove(&id);
        if let Some(c) = &self.canvas {
            c.release(id);
        }
        if self.preview.is_some_and(|(owner, _)| owner == id) {
            self.preview = None;
        }
    }
    pub fn changed(&mut self, id: usize) {
        if id == CHAT {
            self.capture_edit()
        }
        if id == SEARCH {
            self.scroll = 0.
        }
        if id == FIRST && self.pane == Pane::Add {
            self.found = None;
        }
        invalidate(self.hwnd)
    }
    fn capture_edit(&mut self) {
        self.capture_draft(true);
    }
    fn capture(&mut self) {
        self.capture_draft(false);
    }
    fn capture_draft(&mut self, user_edit: bool) {
        if self.room == 0 {
            return;
        }
        let text = self.input.text(CHAT);
        let before = self
            .edits
            .get(&self.room)
            .cloned()
            .unwrap_or_else(|| self.home.draft(self.room));
        if text != before {
            if user_edit {
                self.report_edit(!text.trim().is_empty());
            }
            self.edits.insert(self.room, text.clone());
            self.bridge.send(UserAction::Draft(self.room, text));
        }
    }
    fn open(&mut self, r: Room) {
        self.stop_typing();
        self.stop_player();
        self.reset_bubbles();
        self.capture();
        if self.room != 0 {
            self.positions.insert(self.room, self.offset);
        }
        self.room = r;
        self.start_feedback_timer();
        self.offset = *self.positions.get(&r).unwrap_or(&0.);
        self.pane = Pane::None;
        self.preview = None;
        self.emoji = false;
        self.older = false;
        self.cursor.clear();
        self.members.clear();
        self.history.clear();
        self.center.missing.clear();
        self.center.reset_history = false;
        self.reading.clear();
        let text = self
            .edits
            .get(&r)
            .cloned()
            .unwrap_or_else(|| self.home.draft(r));
        self.input.set(CHAT, &text);
        if r != 0 {
            self.input.focus(CHAT)
        }
        if self
            .home
            .contact(r)
            .is_some_and(|contact| contact.state == 1)
        {
            self.pane = Pane::Detail;
            self.bridge.send(UserAction::Open(0));
        } else {
            self.bridge.send(UserAction::Open(r))
        }
        invalidate(self.hwnd)
    }
    fn panel(&mut self, pane: Pane) {
        self.stop_typing();
        self.stop_player();
        self.cancel_thumbnail();
        self.capture();
        self.center.navigate(self.pane, pane);
        self.pane = pane;
        self.emoji = false;
        self.found = None;
        self.input.set(FIRST, "");
        self.input.set(SECOND, "");
        self.input.set(GENDER, "");
        match pane {
            Pane::Manage => {
                if let Some(g) = self.home.group(self.room) {
                    self.input.set(FIRST, &g.name);
                    self.input.cue(FIRST, "群名称");
                    self.input.focus(FIRST)
                }
            }
            Pane::Remark => {
                self.input.set(FIRST, self.home.remark(self.room));
                self.input.cue(FIRST, "输入备注，留空可清除");
                self.input.focus(FIRST)
            }
            Pane::Profile => {
                self.input
                    .set(FIRST, self.home.me.as_ref().map_or("", |u| &u.nickname));
                self.input.cue(FIRST, "昵称");
                self.input
                    .set(SECOND, self.home.me.as_ref().map_or("", |u| u.bio.as_str()));
                self.input.cue(SECOND, "留空保存即可清除");
                self.input
                    .set(GENDER, self.home.me.as_ref().map_or("", |u| &u.gender));
                self.input
                    .cue(GENDER, "未设置，可自由填写，留空保存即可清除");
                self.input.focus(FIRST)
            }
            Pane::Add | Pane::Join => {
                self.input.cue(
                    FIRST,
                    if pane == Pane::Add {
                        "用户 ID 或完整邮箱地址"
                    } else {
                        "群 ID"
                    },
                );
                self.input.focus(FIRST)
            }
            Pane::Create => {
                self.input.cue(FIRST, "群名称");
                self.input.cue(SECOND, "群简介（可选）");
                self.input.focus(FIRST)
            }
            Pane::None if self.room != 0 => self.input.focus(CHAT),
            Pane::Center | Pane::Devices => {
                self.update_center();
                if self.online {
                    self.bridge.send(UserAction::Sync);
                }
            }
            _ => {}
        }
    }
    fn back(&mut self) {
        if self.preview.take().is_some() {
            self.large = None;
            if let Some(c) = &self.canvas {
                c.release(PREVIEW)
            }
        } else if self.emoji {
            if self.picker.variants.take().is_none() {
                self.emoji = false;
            }
        } else if matches!(self.pane, Pane::Remark | Pane::Manage) {
            self.panel(Pane::Detail)
        } else if self.pane == Pane::Transfer {
            self.panel(self.center.return_to.unwrap_or(Pane::Center))
        } else if self.pane == Pane::Devices && self.center.devices_from.is_some() {
            let previous = self.center.devices_from.take().unwrap_or(Pane::None);
            self.panel(previous)
        } else if self.pane != Pane::None {
            if self.home.contact(self.room).is_some_and(|c| c.state == 1) {
                self.open(0)
            } else {
                self.panel(Pane::None)
            }
        } else if self.room != 0 {
            self.open(0)
        } else if !self.input.text(SEARCH).is_empty() {
            self.input.set(SEARCH, "")
        } else if self.verification.is_some() && !self.busy {
            self.set_verification(None);
        }
    }
    fn set_verification(&mut self, purpose: Option<Verification>) {
        self.verification = purpose;
        self.info = None;
        for id in [PASS, CONFIRM, CODE] {
            self.input.set(id, "");
        }
        self.input.cue(
            PASS,
            match purpose {
                Some(Verification::Reset) => "输入新密码，15 至 128 个字符",
                _ => "输入密码",
            },
        );
        self.input.focus(MAIL);
    }
    fn challenge(&self) -> Option<&EmailChallenge> {
        self.challenges
            .get(&self.verification?)
            .filter(|c| c.email.eq_ignore_ascii_case(self.input.text(MAIL).trim()))
    }
    fn code_delay(&self) -> Duration {
        self.challenge().map_or(Duration::ZERO, |c| {
            c.resend_at.saturating_duration_since(Instant::now())
        })
    }
    fn submit(&mut self, code: bool) {
        if self.busy || self.home.uid() != 0 {
            return;
        }
        let email = self.input.text(MAIL).trim().to_ascii_lowercase();
        if !ripple_client_core::valid_email(&email) {
            self.notice("请输入有效的邮箱地址。");
            return;
        }
        if code {
            let Some(purpose) = self.verification else {
                return;
            };
            if !self.code_delay().is_zero() {
                return;
            }
            self.bridge.send(UserAction::Code(purpose, email))
        } else {
            let pass = Zeroizing::new(self.input.text(PASS));
            if pass.is_empty() {
                self.notice("请输入密码。");
                self.input.focus(PASS);
                return;
            }
            let digits = if let Some(purpose) = self.verification {
                if !ripple_client_core::valid_password(&pass) {
                    self.notice("密码需 15 至 128 个字符，不能全为空白或含控制字符。");
                    self.input.focus(PASS);
                    return;
                }
                if purpose == Verification::Reset
                    && pass != Zeroizing::new(self.input.text(CONFIRM))
                {
                    self.notice("两次输入的新密码不一致。");
                    self.input.focus(CONFIRM);
                    return;
                }
                let Some(challenge) = self.challenge() else {
                    self.notice("请先为当前邮箱获取验证码。");
                    return;
                };
                let value = Zeroizing::new(self.input.text(CODE));
                if value.len() != 6 || !value.bytes().all(|v| v.is_ascii_digit()) {
                    self.notice("请输入 6 位邮箱验证码。");
                    self.input.focus(CODE);
                    return;
                }
                Some((challenge.clone(), value))
            } else {
                None
            };
            self.bridge.send(UserAction::Auth(email, pass, digits))
        }
        self.busy = true;
    }
    fn writable(&self) -> bool {
        self.room != 0
            && self.ringing().is_none()
            && self.pane == Pane::None
            && self.preview.is_none()
            && self.home.contact(self.room).is_none_or(|c| c.state != 1)
    }
    pub fn attach(&mut self, item: Attachment) {
        if self.writable() {
            self.stop_player();
            self.media.insert(self.room, item);
            self.input.focus(CHAT);
            invalidate(self.hwnd)
        } else {
            self.notice("请在私聊中添加附件。")
        }
    }
    fn send(&mut self) {
        if !self.writable() {
            return;
        }
        let text = self.input.text(CHAT);
        if text.len() > 4096 {
            self.notice("单条文字消息不能超过 4096 字节。");
            return;
        }
        let item = self.media.remove(&self.room);
        if item.is_none() && text.trim().is_empty() {
            return;
        }
        let send = SendItem {
            room: self.room,
            op: operation(),
            text: if item.is_some() { String::new() } else { text },
            media: item,
        };
        if send.media.is_none() {
            self.input.set(CHAT, "");
            self.capture()
        }
        self.bridge.send(UserAction::Send(send.clone()));
        self.stop_typing();
        self.pending.push(Pending {
            state: rl::SendState::Unspecified,
            restored_file: false,
            send,
            failed: false,
        });
        self.offset = 0.;
        self.emoji = false;
        self.input.focus(CHAT)
    }
    fn more(&mut self, r: Room) {
        let d = self.home.dialog(r);
        let mut options = vec![
            (1, "查看资料"),
            (
                2,
                if d.pinned {
                    "取消置顶"
                } else {
                    "置顶聊天"
                },
            ),
            (
                3,
                if d.muted {
                    "开启通知"
                } else {
                    "消息免打扰"
                },
            ),
            (
                4,
                if d.archived {
                    "取消归档"
                } else {
                    "归档聊天"
                },
            ),
            (0, ""),
            (5, "移除会话"),
        ];
        if r > 0 && self.home.last(r).is_some() {
            options.push((6, "清空双方记录…"))
        }
        if self.home.friend(r).is_some() {
            options.insert(1, (7, "设置备注"));
        }
        match menu(self.hwnd, &options) {
            1 => {
                if r != self.room {
                    self.open(r)
                }
                self.panel(Pane::Detail)
            }
            n @ 2..=6 => self.manage(r, n),
            7 => {
                if r != self.room {
                    self.open(r);
                }
                self.panel(Pane::Remark)
            }
            _ => {}
        }
    }
    fn manage(&mut self, r: Room, n: i32) {
        let d = self.home.dialog(r);
        let through = self.home.last(r).map_or(0, message_id);
        let cmd = match n {
            2 => UserAction::Patch(r, PIN, !d.pinned, -2),
            3 => UserAction::Patch(r, MUTE, !d.muted, -2),
            4 => UserAction::Patch(r, ARCHIVE, !d.archived, -2),
            5 if ask(self.hwnd, "从我的会话列表移除并清除草稿？聊天记录会保留。") =>
            {
                self.media.remove(&r);
                self.edits.remove(&r);
                UserAction::Patch(r, HIDE, false, through)
            }
            6 if r > 0
                && through > 0
                && ask(
                    self.hwnd,
                    "永久删除双方至此的全部聊天记录，包括对方发送的消息？此操作无法撤销。",
                ) =>
            {
                UserAction::Clear(r, through)
            }
            _ => return,
        };
        self.bridge.send(cmd)
    }
    fn message(&mut self, id: i64, context: bool) {
        let Some(m) = self.history.iter().find(|m| message_id(m) == id) else {
            return;
        };
        if !context && self.center.missing.contains(&id) {
            self.panel(Pane::Devices);
            return;
        }
        let file = file_of(m);
        let mut items = vec![(1, "复制")];
        if file.is_some() {
            items.extend([(2, "在涟音中打开"), (3, "另存为…")])
        }
        if self.room > 0 {
            items.push((4, "为我删除"));
            if m.sender_id == self.home.uid() {
                items.push((5, "为双方撤回"))
            }
        }
        let choice = if context {
            menu(self.hwnd, &items)
        } else if file.is_some() {
            2
        } else {
            return;
        };
        match choice {
            1 => copy(self.hwnd, &summary(m)),
            2 | 3 => {
                let (Some(key), Some(file)) = (m.key, file.cloned()) else {
                    return;
                };
                let Some(ext) = media::extension(&file.mime_type) else {
                    self.notice("暂不支持此类型的附件。");
                    return;
                };
                let path = if choice == 3 {
                    let Some(path) = file_dialog(self.hwnd, false, Some(ext)) else {
                        return;
                    };
                    if path.exists() {
                        self.notice("请选择未使用的文件名。");
                        return;
                    }
                    Some(path)
                } else {
                    let voice = file.mime_type.starts_with("audio/");
                    if voice && self.toggle_voice(id) {
                        return;
                    }
                    self.stop_player();
                    if voice {
                        self.bubbles.voice = Some(bubble::Voice::new(id));
                    }
                    None
                };
                self.bridge
                    .send(UserAction::Download(key, file, path, self.preview_id));
            }
            4 | 5
                if ask(
                    self.hwnd,
                    if choice == 5 {
                        "为双方撤回这条消息？"
                    } else {
                        "从我的记录中删除这条消息？"
                    },
                ) =>
            {
                self.bridge
                    .send(UserAction::Delete(self.room, id, choice == 5))
            }
            _ => {}
        }
    }
    fn new_menu(&mut self) {
        let pane = match menu(
            self.hwnd,
            &[(1, "添加联系人"), (2, "创建群聊"), (3, "加入群聊")],
        ) {
            1 => Pane::Add,
            2 => Pane::Create,
            3 => Pane::Join,
            _ => return,
        };
        self.panel(pane)
    }
    fn action(&mut self, a: Action) {
        use Action::*;
        let r = self.room;
        match a {
            Mode(purpose) => {
                if !self.busy {
                    self.set_verification(purpose);
                }
            }
            Login => self.submit(false),
            Code => self.submit(true),
            Nav(t) => {
                self.tab = t;
                self.scroll = 0.;
                self.input.set(SEARCH, "");
                self.open(0)
            }
            Panel(p) => self.panel(p),
            Center(command) => self.center_action(command),
            New => self.new_menu(),
            Open(r) => self.open(r),
            Back => self.back(),
            Dial(peer, video) => {
                if self.call.is_some() {
                    self.notice("已有通话进行中。");
                } else if !self.online {
                    self.notice("连接已断开，无法通话。");
                } else if peer == r && self.home.friend(peer).is_some() {
                    self.bridge
                        .send(UserAction::Call(CallAction::Dial(peer, video)));
                }
            }
            Answer(id) => {
                if self
                    .ringing()
                    .is_some_and(|call| call.id == id && !call.outgoing)
                {
                    self.bridge.send(UserAction::Call(CallAction::Answer(id)));
                }
            }
            HangUp(id) => {
                if self.call.is_some_and(|call| call.id == id) {
                    self.bridge.send(UserAction::Call(CallAction::HangUp(id)));
                }
            }
            Send => self.send(),
            Retry(i) => {
                if let Some(item) = self.pending.get_mut(i).filter(|p| p.failed) {
                    if item.state == rl::SendState::Failed {
                        self.bridge
                            .send(UserAction::DismissDelivery(item.send.op.clone()));
                        if item.restored_file {
                            self.pending.remove(i);
                            return;
                        }
                        item.send.op = operation();
                        item.state = rl::SendState::Unspecified;
                    }
                    item.failed = false;
                    self.bridge.send(UserAction::Send(item.send.clone()))
                }
            }
            Attach => {
                if let Some(file) = file_dialog(self.hwnd, false, None) {
                    self.attach(Attachment::File(file))
                }
            }
            PreviewDraft => {
                if let Some(item) = self.media.get(&r).cloned() {
                    self.stop_player();
                    self.bridge
                        .send(UserAction::PreviewDraft(item, self.preview_id));
                }
            }
            RemoveMedia => {
                self.stop_player();
                self.media.remove(&r);
            }
            Emoji => {
                self.emoji = !self.emoji;
                self.picker.variants = None;
                self.input.focus(CHAT)
            }
            Category(i) => self.picker.jump(i),
            EmojiPage(rows) => self.picker.scroll(rows),
            Variants(i) => self.picker.expand(i),
            EmojiBackground => self.picker.variants = None,
            Emote(i, choice) => {
                self.input
                    .insert(crate::emoji::CATALOG.groups[i].choices[choice].0);
                self.picker.variants = None;
                self.input.focus(CHAT);
                self.capture_edit()
            }
            Older if !self.older && !self.cursor.is_empty() => {
                self.older = true;
                self.bridge.send(UserAction::Older(r, self.cursor.clone()))
            }
            Older => {}
            Latest => self.offset = 0.,
            Message(id) | Seek(id) => self.message(id, false),
            More => self.more(r),
            Pin => self.manage(r, 2),
            Mute => self.manage(r, 3),
            Archive => self.manage(r, 4),
            Hide => self.manage(r, 5),
            Clear => self.manage(r, 6),
            RenameGroup | GroupPhoto | ToggleApproval | ReviewGroup => {
                let Some(group) = self.home.group(r).filter(|g| g.owner_id == self.home.uid())
                else {
                    return;
                };
                match a {
                    RenameGroup => {
                        let name = self.input.text(FIRST).trim().to_owned();
                        if name.is_empty()
                            || name.chars().count() > 32
                            || name.chars().any(char::is_control)
                        {
                            self.notice("群名称应为 1 至 32 个字符。");
                        } else {
                            self.bridge.send(UserAction::GroupEdit(r, name, None, None))
                        }
                    }
                    GroupPhoto => {
                        if let Some(path) = file_dialog(self.hwnd, true, None) {
                            self.bridge.send(UserAction::GroupEdit(
                                r,
                                String::new(),
                                Some(path),
                                None,
                            ))
                        }
                    }
                    ToggleApproval => {
                        let next = if group.join_policy() == rl::JoinPolicy::Approval {
                            if !ask(self.hwnd,"关闭审批后，知道群号的用户可以直接加入。待处理申请会清空，申请人需重新加入。确定关闭？"){return}
                            rl::JoinPolicy::Open
                        } else {
                            rl::JoinPolicy::Approval
                        };
                        self.bridge
                            .send(UserAction::GroupEdit(r, String::new(), None, Some(next)))
                    }
                    ReviewGroup => self.bridge.send(UserAction::Applications(r)),
                    _ => {}
                }
            }
            Leave => {
                if let Some(g) = self.home.group(r) {
                    let owner = g.owner_id == self.home.uid();
                    if ask(
                        self.hwnd,
                        if owner {
                            "解散此群聊？此操作无法撤销。"
                        } else {
                            "确定退出此群聊？"
                        },
                    ) {
                        self.bridge.send(UserAction::Leave(r, owner))
                    }
                }
            }
            Find => {
                self.found = None;
                let query = self.input.text(FIRST).trim().to_owned();
                if ripple_client_core::lookup(&query).is_some() {
                    self.bridge.send(UserAction::Find(query));
                } else {
                    self.notice("请输入用户 ID 或完整邮箱地址。");
                }
            }
            Join => {
                let Ok(id) = self.input.text(FIRST).trim().parse::<i32>() else {
                    self.notice("请输入数字 ID。");
                    return;
                };
                if id <= 0 {
                    self.notice("ID 必须大于零。");
                    return;
                }
                self.bridge.send(UserAction::Join(id))
            }
            Request => {
                if let Some(u) = &self.found {
                    let id = u.user_id;
                    self.bridge.send(UserAction::Contact(
                        Method::RequestContact as _,
                        id.into(),
                        false,
                    ));
                    self.tab = Tab::People;
                    self.open(0)
                }
            }
            Decide(accept) => {
                if let Some(c) = self.home.contact(r) {
                    self.bridge.send(UserAction::Contact(
                        Method::DecideContact as _,
                        c.application_id,
                        accept,
                    ));
                    self.open(0)
                }
            }
            Create => {
                let name = self.input.text(FIRST).trim().to_owned();
                if name.is_empty() {
                    self.notice("请输入群名称。")
                } else {
                    self.bridge
                        .send(UserAction::Create(name, self.input.text(SECOND)))
                }
            }
            Photo => {
                if let Some(path) = file_dialog(self.hwnd, true, None) {
                    self.bridge.send(UserAction::Profile(ProfileEdit {
                        owner: self.home.uid(),
                        nickname: None,
                        photo: Some(path),
                        bio: None,
                        gender: None,
                    }))
                }
            }
            SaveRemark => {
                let value = self.input.text(FIRST);
                let trimmed = value.trim();
                if self.pane != Pane::Remark || self.home.friend(r).is_none() {
                    self.notice("仅支持为已添加的好友设置备注。");
                } else if value.chars().any(char::is_control) || trimmed.chars().count() > 32 {
                    self.notice("备注最多 32 个字符，不能包含控制字符。");
                } else if !self.online {
                    self.notice("连接已断开，请稍后再保存。");
                } else {
                    self.bridge.send(UserAction::Remark(r, trimmed.to_owned()));
                }
            }
            Nickname => {
                let Some(current) = &self.home.me else { return };
                let [Some(name), Some(bio), Some(gender)] =
                    [FIRST, SECOND, GENDER].map(|field| self.input.profile_text(field))
                else {
                    self.notice("个人资料中含有无效字符，请检查输入。");
                    return;
                };
                match ProfileEdit::text(current, name, bio, gender) {
                    Ok(Some(edit)) => self.bridge.send(UserAction::Profile(edit)),
                    Ok(None) => self.notice("个人资料没有变化。"),
                    Err(message) => self.notice(message),
                }
            }
            Theme | Silent | Previews | Tray => {
                match a {
                    Theme => {
                        self.settings.theme = (self.settings.theme + 1) % 3;
                        self.configure()
                    }
                    Silent => self.settings.silent = !self.settings.silent,
                    Previews => self.settings.preview = !self.settings.preview,
                    _ => self.settings.close_exits = !self.settings.close_exits,
                }
                self.bridge.send(UserAction::Settings(self.settings));
            }
            Purge => {
                if ask(
                    self.hwnd,
                    "清除本机缓存的聊天记录和媒体？草稿、登录状态与云端记录会保留。",
                ) {
                    self.stop_player();
                    self.reset_bubbles();
                    self.bridge.send(UserAction::Purge)
                }
            }
            Logout => {
                if ask(self.hwnd, "退出这台电脑上的涟音账号？") {
                    self.stop_typing();
                    self.capture();
                    self.bridge.send(UserAction::Logout)
                }
            }
            Sync => self.bridge.send(UserAction::Sync),
            Portrait(id) => {
                self.stop_player();
                if id == BOT {
                    self.preview = Some((BRAND, 1.))
                } else if self.avatars.contains_key(&id) {
                    self.preview = Some((id, 1.))
                }
            }
            Link | License => {
                let target = if a == Link {
                    "https://github.com/iqosjay/Ripple"
                } else {
                    "https://github.com/iqosjay/Ripple/blob/dev/LICENSE"
                };
                unsafe {
                    ShellExecuteW(
                        self.hwnd,
                        wide("open").as_ptr(),
                        wide(target).as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
            CopyId(id) => {
                copy(self.hwnd, &id.abs().to_string());
                self.notice("已复制 ID。")
            }
        }
        invalidate(self.hwnd)
    }
    pub fn key(&mut self, key: u16, hwnd: HWND) -> bool {
        // Never accept a ringing call via the Enter meant for a chat draft.
        if let Some(call) = self.ringing() {
            match key {
                VK_ESCAPE => self.action(Action::HangUp(call.id)),
                VK_F6 if !call.outgoing => self.action(Action::Answer(call.id)),
                _ => return false,
            }
            return true;
        }
        if composing(hwnd) {
            return false;
        }
        let chat = self.home.uid() > 0;
        match key {
            VK_ESCAPE => self.back(),
            VK_TAB => self.input.tab(down(VK_SHIFT)),
            VK_RETURN if !down(VK_SHIFT) => match self.input.focused() {
                Some(CHAT) => self.send(),
                Some(MAIL) => self.input.focus(PASS),
                Some(PASS) if self.verification == Some(Verification::Reset) => {
                    self.input.focus(CONFIRM)
                }
                Some(CONFIRM) => self.input.focus(CODE),
                Some(PASS | CODE) => self.submit(false),
                Some(FIRST | SECOND | GENDER) => match self.pane {
                    Pane::Profile => self.action(Action::Nickname),
                    Pane::Remark => self.action(Action::SaveRemark),
                    Pane::Manage => self.action(Action::RenameGroup),
                    Pane::Create => self.action(Action::Create),
                    Pane::Join => self.action(Action::Join),
                    Pane::Add => self.action(Action::Find),
                    _ => {}
                },
                Some(SEARCH) => {
                    let v = self.home.rooms(
                        self.tab == Tab::People,
                        self.tab == Tab::Archive,
                        &self.input.text(SEARCH),
                    );
                    if let Some(&r) = v.first() {
                        self.open(r)
                    }
                }
                _ => return false,
            },
            VK_F if chat && down(VK_CONTROL) => {
                if self.w < 780. {
                    self.open(0)
                }
                self.input.focus(SEARCH)
            }
            VK_N if chat && down(VK_CONTROL) => self.panel(Pane::Add),
            VK_I if chat && down(VK_CONTROL) => self.panel(Pane::Center),
            VK_O if self.writable() && down(VK_CONTROL) => self.action(Action::Attach),
            VK_V if self.writable() && self.input.focused() == Some(CHAT) && down(VK_CONTROL) => {
                if let Some(data) = paste_photo(self.hwnd) {
                    self.attach(Attachment::Bitmap(Arc::new(data)))
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        invalidate(self.hwnd);
        true
    }
    fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, a)| *a)
    }
    pub fn point(&mut self, x: f32, y: f32, msg: u32) {
        if self.drag_voice(x, msg) {
            return;
        }
        if self.resizing {
            if msg == WM_MOUSEMOVE {
                self.column = (x - 68.).clamp(260., 430.);
                invalidate(self.hwnd)
            }
            return;
        }
        if self.w >= 780.
            && self.home.uid() > 0
            && self.ringing().is_none()
            && (x - self.split()).abs() < 3.
            && self.preview.is_none()
        {
            unsafe {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEWE));
            }
            if msg == WM_LBUTTONDOWN {
                self.resizing = true;
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            return;
        }
        let hit = self.hit(x, y);
        if hit != self.hover {
            self.hover = hit;
            invalidate(self.hwnd)
        }
        if hit.is_some() {
            unsafe {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
            }
        }
        if let Some(a) = hit {
            if msg == WM_LBUTTONDOWN {
                if let Action::Seek(id) = a {
                    self.begin_seek(id, x)
                } else {
                    self.action(a)
                }
            } else if msg == WM_RBUTTONUP {
                match a {
                    Action::Open(r) if self.home.contact(r).is_none_or(|x| x.state == 2) => {
                        self.more(r)
                    }
                    Action::Emote(i, _) => self.action(Action::Variants(i)),
                    Action::Message(id) | Action::Seek(id) => self.message(id, true),
                    _ => {}
                }
            }
        } else if msg == WM_LBUTTONDOWN {
            self.dismiss_picker();
        }
    }
    pub fn wheel(&mut self, x: f32, y: f32, delta: f32) {
        if self.preview.is_some() || self.ringing().is_some() || self.bubbles.dragging() {
            return;
        }
        if self.emoji && self.picker.bounds.contains(x, y) {
            self.picker.scroll((-delta * 3.).round() as i32);
        } else if self.w >= 780. && x < self.split() || self.room == 0 && self.pane == Pane::None {
            self.scroll = (self.scroll - delta * 62.).clamp(0., self.max_scroll);
        } else if matches!(self.pane, Pane::Center | Pane::Devices) {
            self.center.scroll = (self.center.scroll - delta * 60.).clamp(0., self.center.limit);
        } else {
            self.offset = (self.offset + delta * 65.).clamp(0., self.max_offset);
        }
        invalidate(self.hwnd)
    }
}
#[cfg(test)]
#[path = "render_test.rs"]
mod render_test;
