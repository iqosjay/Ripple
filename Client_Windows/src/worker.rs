//! One worker owns both the RPC stream and SQLite. Window messages carry no user data.
use crate::{
    media,
    model::*,
    storage::{Settings, Storage},
};
use ripple_client_core::{
    operation,
    rl::{
        self, download_chunk_request::Source, request::Payload as Q, response::Payload as R, Method,
    },
    Client, Signal, Status,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        mpsc::{channel, Receiver, Sender, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
#[path = "calls.rs"]
mod calls;
#[path = "profile.rs"]
mod profile;
#[path = "security.rs"]
mod security;

pub const DATA: u32 = WM_APP + 4;
type Rpc<T = ()> = Result<T, Status>;
pub struct Bridge {
    tx: Sender<UserAction>,
    pub notify: Notifier,
    pub events: Receiver<Event>,
    wake: Arc<Mutex<Option<Signal>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Bridge {
    #[cfg(test)]
    pub fn detached() -> Self {
        Self::detached_with_requests().0
    }

    #[cfg(test)]
    pub fn detached_with_requests() -> (Self, Receiver<UserAction>) {
        let (events, rx) = channel();
        let (tx, requests) = channel();
        let bridge = Self {
            tx,
            notify: Notifier { hwnd: 0, events },
            events: rx,
            wake: Default::default(),
            worker: None,
        };
        (bridge, requests)
    }

    pub fn start(hwnd: isize) -> Self {
        let (tx, requests) = channel();
        let (events, rx) = channel();
        let wake = Arc::new(Mutex::new(None));
        let signal = wake.clone();
        let output = Notifier { hwnd, events };
        let notify = output.clone();
        let worker = std::thread::spawn(move || {
            let Ok(db) = Storage::open() else {
                notify.send(Event::Failure(
                    "无法打开本机受保护的存储。请检查 Windows 用户权限。",
                ));
                return;
            };
            media::purge_previews();
            let settings = db
                .get::<Settings>("settings")
                .ok()
                .flatten()
                .unwrap_or_default();
            notify.send(Event::Settings(settings));
            let mut w = Worker {
                db,
                notify,
                home: Snapshot::default(),
                room: 0,
                avatars: HashMap::new(),
                jobs: VecDeque::new(),
                room_jobs: VecDeque::new(),
                thumbnail: None,
                originals: media::Originals::default(),
                drafts: DraftSchedule::default(),
                synced: Instant::now(),
                groups_refreshed: Instant::now(),
                observed: false,
                profiles_dirty: false,
                calls: calls::Calls::default(),
                center: security::Jobs::default(),
            };
            if w.db.id.uid > 0 {
                w.restore()
            } else {
                w.notify.send(Event::Login)
            }
            w.run(requests, signal);
        });
        Self {
            tx,
            notify: output,
            events: rx,
            wake,
            worker: Some(worker),
        }
    }
    pub fn send(&self, a: UserAction) {
        let exit = matches!(a, UserAction::Quit | UserAction::Logout);
        let _ = self.tx.send(a);
        if let Ok(guard) = self.wake.lock() {
            if let Some(s) = guard.as_ref() {
                s.wake();
                if exit {
                    s.cancel_transfer()
                }
            }
        }
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            // The UI drops its bridge after the message loop ends. Drain queued writes in order
            // before the process exits, including when the loop stops without a WM_CLOSE.
            self.send(UserAction::Quit);
            let _ = worker.join();
        }
    }
}

#[derive(Clone)]
pub struct Notifier {
    hwnd: isize,
    events: Sender<Event>,
}
impl Notifier {
    pub fn send(&self, e: Event) {
        if self.events.send(e).is_ok() && self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as _, DATA, 0, 0);
            }
        }
    }
}
// Deadlines are local to each room. An inaccessible conversation must not block other drafts.
#[derive(Default)]
struct DraftSchedule(HashMap<Room, Instant>);

impl DraftSchedule {
    fn edited(&mut self, room: Room, now: Instant) {
        self.0.insert(room, now + Duration::from_millis(1100));
    }

    fn defer(&mut self, room: Room, now: Instant) {
        self.0.insert(room, now + Duration::from_secs(30));
    }

    fn next(&self, now: Instant) -> Option<(Room, Duration)> {
        self.0
            .iter()
            .min_by_key(|(_, when)| *when)
            .map(|(&room, when)| (room, when.saturating_duration_since(now)))
    }
}

struct ThumbnailJob {
    token: usize,
    key: rl::MessageKey,
    file: rl::FileInfo,
    transfer: ripple_client_core::Download,
}

struct Worker {
    db: Storage,
    notify: Notifier,
    home: Snapshot,
    room: Room,
    avatars: HashMap<Room, Vec<u8>>,
    jobs: VecDeque<Room>,
    room_jobs: VecDeque<(Room, bool)>,
    thumbnail: Option<ThumbnailJob>,
    originals: media::Originals,
    drafts: DraftSchedule,
    synced: Instant,
    groups_refreshed: Instant,
    observed: bool,
    profiles_dirty: bool,
    calls: calls::Calls,
    center: security::Jobs,
}
fn message(s: Status) -> &'static str {
    match s {
        Status::Invalid => "输入不符合要求，请检查后重试。",
        Status::InvalidCode => "验证码错误或已过期。",
        Status::RateLimited => "操作过于频繁，请稍后再试。",
        Status::Rejected => "登录凭据无效，请重试。",
        Status::Tls => "安全连接失败，请检查服务器证书。",
        Status::PermissionDenied => "无权操作，请检查好友关系或群成员身份。",
        Status::NotFound => "未找到对应的用户、群或消息。",
        Status::Unsupported => "服务器暂不支持此操作。",
        Status::CallBusy => "对方正在通话中，请稍后再试。",
        Status::Pending => "消息已保存，重新连接后将核对发送结果。",
        Status::PeerOffline => "对方暂时不在线，无法接通。",
        Status::Unavailable => "操作未完成，请稍后重试。",
        Status::Protocol => "响应格式异常，正在重新连接。",
        _ => "连接中断，请稍后重试。",
    }
}
fn avatar_changes(
    home: &Snapshot,
    displayed: &mut HashMap<Room, Vec<u8>>,
) -> (VecDeque<Room>, Vec<Room>) {
    let mut jobs = VecDeque::new();
    let mut removed = Vec::new();
    let mut visible = HashSet::new();
    for (room, version) in home.visible_avatars() {
        visible.insert(room);
        if displayed.get(&room).map(Vec::as_slice) != Some(version) {
            jobs.push_back(room);
        }
    }
    displayed.retain(|&room, _| {
        let keep = visible.contains(&room);
        if !keep {
            removed.push(room);
        }
        keep
    });
    (jobs, removed)
}

impl Worker {
    fn restore(&mut self) {
        let uid = self.db.id.uid;
        self.restore_history_markers(uid);
        self.notify.send(Event::CenterPreferences(
            self.db
                .get(&format!("{uid}.center"))
                .ok()
                .flatten()
                .unwrap_or_default(),
        ));
        self.home = self
            .db
            .get::<Snapshot>(&format!("{uid}.home"))
            .ok()
            .flatten()
            .filter(|s| s.uid() == uid)
            .unwrap_or_else(|| Snapshot {
                me: Some(rl::User {
                    user_id: uid,
                    ..Default::default()
                }),
                ..Default::default()
            });
        // A new connection must establish visibility before showing other people's cards.
        self.home.contacts.clear();
        let now = Instant::now();
        self.drafts.0.clear();
        for &room in self.home.unsynced.keys() {
            self.drafts.edited(room, now);
        }
        self.notify.send(Event::Home(Box::new(self.home.clone())));
    }
    fn publish(&self) {
        if self
            .db
            .put(&format!("{}.home", self.db.id.uid), &self.home)
            .is_err()
        {
            self.notify.send(Event::Info("本机缓存写入失败。"))
        }
        self.notify.send(Event::Home(Box::new(self.home.clone())))
    }
    fn clear(&mut self) {
        self.thumbnail = None;
        self.originals = Default::default();
        if self.db.sign_out().is_err() {
            self.notify.send(Event::Failure("无法清除本机登录凭据。"));
            return;
        }
        self.home = Default::default();
        self.center = Default::default();
        self.drafts.0.clear();
        self.observed = false;
        self.profiles_dirty = false;
        self.room = 0;
        self.avatars.clear();
        self.jobs.clear();
        self.room_jobs.clear();
        media::purge_previews();
        self.notify.send(Event::Login)
    }
    fn resume_delivery(&self, c: &mut Client) -> Rpc {
        let (_, _, path) = crate::storage::endpoint().map_err(|_| Status::Io)?;
        c.configure_delivery(&path)?;
        // Subscribe before reading the first upper bound, including on reconnect.
        c.contacts(Method::ListContacts as i32, 0, &[], false)?;
        c.poll_current()?;
        self.deliveries(c)
    }

    fn deliveries(&self, c: &Client) -> Rpc {
        for room in c.delivery_rooms()? {
            let removed = c.deleted_messages(room)?;
            if !removed.is_empty() {
                let key = self.history_key(room);
                if let Ok(Some(mut page)) = self.db.get::<rl::GetHistoryResponse>(&key) {
                    let before = page.messages.len();
                    page.messages
                        .retain(|m| removed.binary_search(&message_id(m)).is_err());
                    if before != page.messages.len() {
                        self.db.put(&key, &page).map_err(|_| Status::Io)?;
                    }
                }
                self.notify.send(Event::Removed(room, removed));
            }
            for entry in c.delivery_records(room)? {
                if entry.deleted {
                    self.notify.send(Event::Sent(entry.operation.clone(), true));
                    c.acknowledge_delivery(&entry.operation)?;
                } else {
                    self.notify.send(Event::Delivery(room, Box::new(entry)));
                }
            }
        }
        Ok(())
    }

    fn connect(&mut self) -> Rpc<Client> {
        let (ip, port) = self.db.server.split_once(':').ok_or(Status::Invalid)?;
        let id = &self.db.id;
        let open = || {
            Client::open(
                ip,
                port.parse().map_err(|_| Status::Invalid)?,
                &self.db.ca,
                &id.device,
                rl::Platform::WindowsDesktop,
            )
        };
        let mut c = open()?;
        if id.uid > 0 {
            c.set_device_secret(&id.device_secret)?;
            let refreshed = match c.resume(&id.access) {
                Ok(()) => false,
                Err(Status::Rejected) => {
                    // The server may close the stream on session replacement.
                    c = open()?;
                    c.set_device_secret(&id.device_secret)?;
                    match c.refresh(&id.refresh, &id.op) {
                        Ok(()) => true,
                        Err(Status::Rejected) => {
                            self.clear();
                            return Err(Status::Rejected);
                        }
                        Err(e) => return Err(e),
                    }
                }
                Err(e) => return Err(e),
            };
            if c.user_id() != id.uid || c.session_id() != id.session {
                return Err(Status::Protocol);
            }
            self.resume_delivery(&mut c)?;
            if refreshed {
                self.db.sign_in(&c).map_err(|_| Status::Unavailable)?;
            }
        }
        Ok(c)
    }
    fn run(&mut self, requests: Receiver<UserAction>, signal: Arc<Mutex<Option<Signal>>>) {
        use UserAction::*;
        let mut client: Option<Client> = None;
        let mut retry = Instant::now();
        let mut delay = 1;
        let mut pending = None;
        loop {
            let request = pending.take().or_else(|| match requests.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(TryRecvError::Disconnected) => Some(Quit),
                _ => None,
            });
            let implicit = request.is_none();
            let hint = matches!(request, Some(Typing(..)));
            let transfer = matches!(request, Some(HistoryRequest(_) | HistoryReview(..)));
            let review = matches!(request, Some(DecideGroup(..)))
                || matches!(request,
                Some(Contact(method, _, _)) if method == Method::DecideContact as i32);
            if transfer && (client.is_none() || self.db.id.uid == 0) {
                self.notify.send(Event::HistoryReady);
                self.notify.send(Event::Info("请重新连接后核对设备。"));
                continue;
            }
            match request.as_ref() {
                Some(CenterPreferences(uid, state)) => {
                    if *uid > 0
                        && self.db.id.uid == *uid
                        && self.db.put(&format!("{uid}.center"), state).is_err()
                    {
                        self.notify.send(Event::Info("未能保存通知已读状态。"));
                    }
                    continue;
                }
                Some(Quit) => {
                    self.calls.disconnect(&self.notify);
                    media::purge_previews();
                    break;
                }
                Some(PreviewDraft(item, id)) => {
                    self.preview(*id, media::preview_draft(item));
                    continue;
                }
                Some(Thumbnail(id, room, key, file)) => {
                    self.thumbnail = None;
                    if client.is_some() && *room == self.room && self.db.id.uid > 0 {
                        if let Some(bytes) = self.originals.get(*key, file) {
                            self.notify
                                .send(media::thumbnail(*id, bytes, &file.mime_type));
                            continue;
                        }
                        if let Ok(transfer) = ripple_client_core::Download::new(
                            Source::Message(*key),
                            &file.file_id,
                            &file.sha256,
                            file.size_bytes as usize,
                        ) {
                            self.thumbnail = Some(ThumbnailJob {
                                token: *id,
                                key: *key,
                                file: file.clone(),
                                transfer,
                            });
                            continue;
                        }
                    }
                    self.notify.send(Event::Thumbnail(*id, None));
                    continue;
                }
                Some(CancelThumbnail) => {
                    self.thumbnail = None;
                    continue;
                }
                Some(RetainMedia(room, ids)) => {
                    if *room == self.room {
                        self.originals.retain(ids);
                    }
                    continue;
                }
                Some(Settings(s)) => {
                    if self.db.put("settings", s).is_err() {
                        self.notify.send(Event::Info("设置未保存。"))
                    }
                    continue;
                }
                Some(Purge) => {
                    self.thumbnail = None;
                    self.originals = Default::default();
                    media::purge_previews();
                    if self.db.purge().is_ok() {
                        self.publish();
                        self.notify
                            .send(Event::Info("已清除本机历史记录与媒体缓存。"))
                    }
                    continue;
                }
                Some(Logout) => {
                    self.calls.disconnect(&self.notify);
                    self.clear();
                    if let Some(mut c) = client.take() {
                        let _ = c.logout();
                    }
                    continue;
                }
                Some(Profile(edit)) => {
                    if let Err(reason) = self.save_edit(edit) {
                        self.notify.send(Event::Info(reason));
                        self.notify.send(Event::Ready);
                        continue;
                    }
                }
                Some(Call(_)) if client.is_none() || self.db.id.uid == 0 => {
                    self.notify.send(Event::Info("连接已断开，无法通话。"));
                    continue;
                }
                // Never reconnect to publish an old edit. A rejected live RPC still needs
                // the normal access refresh path, even when the UI needs no feedback.
                Some(Typing(peer, active, when))
                    if client.is_none()
                        || self.db.id.uid == 0
                        || self.room != *peer
                        || self.home.friend(*peer).is_none()
                        || *active && when.elapsed() >= Duration::from_secs(3) =>
                {
                    continue;
                }
                Some(Draft(r, text)) if self.db.id.uid > 0 => {
                    if self.home.draft(*r) != *text {
                        self.home.unsynced.insert(*r, text.clone());
                        self.drafts.edited(*r, Instant::now());
                        self.publish();
                    }
                    continue;
                }
                Some(Open(r)) => {
                    self.thumbnail = None;
                    self.originals = Default::default();
                    self.room = *r;
                    if *r == 0 {
                        continue;
                    }
                    if let Ok(Some(page)) =
                        self.db.get::<rl::GetHistoryResponse>(&self.history_key(*r))
                    {
                        self.notify.send(Event::History(*r, page, false))
                    }
                }
                None if self.db.id.uid == 0 || client.is_none() && Instant::now() < retry => {
                    pending = match requests.recv_timeout(if self.db.id.uid == 0 {
                        Duration::from_secs(3600)
                    } else {
                        retry.saturating_duration_since(Instant::now())
                    }) {
                        Ok(cmd) => Some(cmd),
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Some(Quit),
                        _ => None,
                    };
                    continue;
                }
                _ => {}
            }
            let preview = match &request {
                Some(Download(_, _, None, id)) => Some(*id),
                _ => None,
            };
            let sending = match &request {
                Some(Send(item)) => Some(item.op.clone()),
                _ => None,
            };
            let editing = matches!(request, Some(Profile(_)));
            let opening = client.is_none();
            let result = (|| -> Rpc {
                if client.is_none() {
                    let c = self.connect()?;
                    if let Ok(mut guard) = signal.lock() {
                        *guard = Some(c.signal())
                    }
                    client = Some(c);
                    if self.db.id.uid > 0 {
                        let c = client.as_mut().unwrap();
                        self.submit_edit(c)?;
                        self.load_profile(c)?;
                        self.sync(c, true, true)?;
                        self.refresh_members(c, self.room)?;
                        self.calls.watch(c)?;
                        self.notify.send(Event::Online(true));
                    }
                }
                let c = client.as_mut().unwrap();
                match request {
                    Some(Call(action)) => self.calls.command(c, &self.notify, action)?,
                    Some(Typing(peer, active, _)) => {
                        let action = if active {
                            rl::ChatAction::Typing
                        } else {
                            rl::ChatAction::Idle
                        };
                        c.set_chat_action(peer, action)?;
                    }
                    Some(cmd) => self.command(c, cmd)?,
                    None => self.idle(c)?,
                }
                self.calls.drain(c, &self.notify)
            })();
            if let Some(c) = client.as_mut() {
                self.chat_actions(c);
                self.profile_changes(c);
            }
            match result {
                Ok(()) => {
                    delay = 1;
                    // The signed-out worker sleeps without heartbeats while the user checks email.
                    if self.db.id.uid == 0 {
                        client = None;
                    }
                }
                Err(e) => {
                    if let Some(id) = preview {
                        self.notify.send(Event::PreviewFailed(id));
                    }
                    if let Some(op) = sending.filter(|_| e != Status::Pending) {
                        self.notify.send(Event::Sent(op, false))
                    }
                    if matches!(
                        e,
                        Status::Io
                            | Status::Pending
                            | Status::Timeout
                            | Status::Tls
                            | Status::Protocol
                            | Status::Rejected
                    ) || opening
                        || implicit
                        || editing
                        || self.db.id.uid == 0
                    {
                        self.calls.disconnect(&self.notify);
                        self.thumbnail = None;
                        self.center.next = None;
                        client = None;
                        retry = Instant::now() + Duration::from_secs(delay);
                        delay = (delay * 2).min(30);
                        if self.db.id.uid > 0 {
                            self.invalidate_profiles();
                        }
                        self.notify.send(Event::Online(false));
                    }
                    if transfer
                        && matches!(
                            e,
                            Status::Invalid | Status::NotFound | Status::PermissionDenied
                        )
                    {
                        self.notify
                            .send(Event::Info("请求已失效或设备已变更，请刷新通知中心。"));
                    } else if !hint && (!implicit || e == Status::Rejected) {
                        self.notify.send(Event::Info(message(e)))
                    }
                }
            }
            if !implicit && !hint {
                self.notify.send(Event::Ready)
            }
            if transfer {
                self.notify.send(Event::HistoryReady);
            }
            if review {
                self.notify.send(Event::ReviewReady);
            }
        }
    }
    fn chat_actions(&self, c: &mut Client) {
        for update in c.take_chat_actions() {
            let expires = Instant::now() + Duration::from_millis(update.remaining_ms.max(0) as u64);
            self.notify
                .send(Event::ChatAction(update.peer_id, update.action, expires));
        }
    }
    fn preview(&self, id: usize, result: Option<media::Preview>) {
        self.notify.send(match result {
            Some(data) => Event::Preview(id, data),
            None => Event::PreviewFailed(id),
        });
    }
    fn load_profile(&mut self, c: &mut Client) -> Rpc {
        let user = c.find_user(self.db.id.uid)?;
        self.home.set_profile(user);
        Ok(())
    }
    fn advance_thumbnail(&mut self, c: &mut Client) -> Rpc {
        let Some(mut job) = self.thumbnail.take() else {
            return Ok(());
        };
        match job.transfer.advance(c) {
            Ok(None) => self.thumbnail = Some(job),
            Ok(Some(data)) => {
                let bytes = self.originals.insert(job.key, job.file.clone(), data);
                self.notify
                    .send(media::thumbnail(job.token, bytes, &job.file.mime_type));
            }
            Err(e) => {
                self.notify.send(Event::Thumbnail(job.token, None));
                return Err(e);
            }
        }
        Ok(())
    }
    fn idle(&mut self, c: &mut Client) -> Rpc {
        if std::mem::take(&mut self.profiles_dirty) {
            self.load_profile(c)?;
            self.sync(c, true, false)?;
            return self.refresh_members(c, self.room);
        }
        let due = self.drafts.next(Instant::now());
        if let Some((r, Duration::ZERO)) = due {
            if let Some(text) = self.home.unsynced.get(&r).cloned() {
                match self.patch(c, r, 0, false, -2, Some(&text)) {
                    Ok(()) => {
                        self.home.unsynced.remove(&r);
                        self.drafts.0.remove(&r);
                        self.publish()
                    }
                    Err(Status::PermissionDenied | Status::NotFound | Status::Invalid) => {
                        self.drafts.defer(r, Instant::now());
                        self.notify.send(Event::Info("草稿仅保存在本机。"))
                    }
                    Err(e) => return Err(e),
                }
            } else {
                self.drafts.0.remove(&r);
            }
        } else if let Some(ticket) = self.center.next.take() {
            self.transfer_batch(c, ticket)?;
        } else if let Some(r) = self.center.groups.pop_front() {
            self.load_applications(c, r)?;
        } else if let Some((r, observed)) = self.room_jobs.pop_front() {
            if r != self.room {
                let result = c.group(Method::GetHistory as i32, -r, &[], "", &[], "", &[], 0, 0);
                if let Ok(R::GetHistory(page)) = result {
                    if let Some(last) = page.messages.last() {
                        if message_id(last) > self.home.last(r).map_or(0, message_id) {
                            if observed
                                && last.sender_id != self.home.uid()
                                && !self.home.dialog(r).muted
                            {
                                self.notify.send(Event::Notice(
                                    r,
                                    self.home.name(r),
                                    summary(last),
                                ));
                            }
                            self.home.group_tips.retain(|m| {
                                m.key.is_some_and(|k| k.conversation_id != -(r as i64))
                            });
                            self.home.group_tips.push(last.clone());
                            self.publish()
                        }
                    }
                }
            }
        } else if let Some(r) = self.jobs.pop_front() {
            if r < 0 {
                self.group_avatar(c, r)?;
            } else if let Some(file) = self.home.user(r).and_then(|u| u.avatar.clone()) {
                self.avatar(c, r, file)?;
            }
        } else if self.thumbnail.is_some() {
            // Yield after each chunk to service chat, calls and due drafts on the same RPC stream.
            if let Err(
                e @ (Status::Io
                | Status::Tls
                | Status::Timeout
                | Status::Rejected
                | Status::Protocol),
            ) = self.advance_thumbnail(c)
            {
                return Err(e);
            }
        } else {
            let wait = due.map_or(4000, |(_, delay)| delay.as_millis().clamp(1, 4000) as i32);
            c.await_current(wait)?;
            self.chat_actions(c);
            self.calls.drain(c, &self.notify)?;
        }
        let inbox = c.take_inbox_change();
        if inbox {
            self.deliveries(c)?;
        }
        let groups = c.take_group_change();
        if inbox || groups || self.synced.elapsed() > Duration::from_secs(25) {
            self.sync(
                c,
                groups || self.groups_refreshed.elapsed() > Duration::from_secs(90),
                inbox || groups,
            )?;
        }
        Ok(())
    }
    fn sync(&mut self, c: &mut Client, groups: bool, history: bool) -> Rpc {
        let previous = self.home.clone();
        let restored = self.sync_security(c)?;
        let R::ListContacts(contacts) = c.contacts(Method::ListContacts as i32, 0, &[], false)?
        else {
            return Err(Status::Protocol);
        };
        if self.profile_changes(c) {
            return Ok(());
        }
        self.home.replace_contacts(contacts.contacts);
        let R::ListConversations(list) = c.direct(
            Method::ListConversations as i32,
            0,
            &[],
            "",
            &[],
            &[],
            false,
            0,
            0,
        )?
        else {
            return Err(Status::Protocol);
        };
        self.home.conversations = list.conversations;
        self.notify.send(Event::MissingSummary(
            self.home
                .conversations
                .iter()
                .filter_map(|v| v.last_message.as_ref())
                .any(|msg| security::missing(c, msg)),
        ));
        if groups {
            let R::ListGroups(list) =
                c.group(Method::ListGroups as i32, 0, &[], "", &[], "", &[], 0, 0)?
            else {
                return Err(Status::Protocol);
            };
            self.home.groups = list.groups;
            self.center.groups = self
                .home
                .groups
                .iter()
                .filter(|g| g.owner_id == self.home.uid() && g.pending_count > 0)
                .map(|g| -g.group_id)
                .collect();
            self.room_jobs = self
                .home
                .groups
                .iter()
                .map(|g| (-g.group_id, self.observed))
                .collect();
            self.home.group_tips.retain(|msg| {
                self.home.groups.iter().any(|g| {
                    msg.key
                        .is_some_and(|k| k.conversation_id == g.group_id as i64)
                })
            });
            self.groups_refreshed = Instant::now();
        }
        loop {
            let R::SyncDialogs(update) = c.dialogs(0, self.home.cursor, None, 0, 0, -2)? else {
                return Err(Status::Protocol);
            };
            if let Some(last) = update.dialogs.last() {
                self.home.cursor = last.revision;
            }
            self.home.merge(update.dialogs);
            if !update.more {
                break;
            }
        }
        if self.profile_changes(c) {
            return Ok(());
        }
        if self.observed {
            for row in &self.home.conversations {
                let r = peer(self.home.uid(), row.conversation_id);
                if let Some(msg) = &row.last_message {
                    if msg.sender_id != self.home.uid()
                        && message_id(msg) > previous.last(r).map_or(0, message_id)
                        && row.unread_count > 0
                        && !self.home.dialog(r).muted
                    {
                        self.notify
                            .send(Event::Notice(r, self.home.name(r), summary(msg)))
                    }
                }
            }
        }
        self.observed = true;
        self.refresh_avatars();
        self.publish();
        if self.room != 0
            && (history
                || groups
                || restored
                || self.home.last(self.room) != previous.last(self.room))
        {
            if self.home.group(self.room).is_none()
                && self.home.contact(self.room).is_none_or(|c| c.state != 2)
            {
                self.room = 0;
                self.notify.send(Event::Open(0))
            } else {
                self.history(c, self.room, &[])?;
            }
        }
        self.synced = Instant::now();
        Ok(())
    }
    fn refresh_avatars(&mut self) {
        let (jobs, removed) = avatar_changes(&self.home, &mut self.avatars);
        self.jobs = jobs;
        for r in removed {
            if r > 0 && self.db.clear_avatar(r).is_err() {
                self.notify.send(Event::Info("本机头像缓存清理失败。"));
            }
        }
    }
    fn discard_avatar(&mut self, r: Room, version: Vec<u8>) {
        self.avatars.remove(&r);
        if r > 0 && self.db.clear_avatar(r).is_err() {
            self.notify.send(Event::Info("本机头像缓存清理失败。"));
        }
        self.notify.send(Event::AvatarUnavailable(r, version));
    }
    fn avatar(&mut self, c: &mut Client, r: Room, f: rl::FileInfo) -> Rpc {
        let k = format!("{}.avatar.{}", self.db.id.uid, r);
        let cached = self.db.get::<Vec<u8>>(&k).ok().flatten().filter(|v| {
            aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, v).as_ref() == f.sha256
        });
        let downloaded = cached.is_none();
        let data = match cached {
            Some(data) => data,
            None => {
                match c.download(
                    Source::UserId(r),
                    &f.file_id,
                    &f.sha256,
                    f.size_bytes as usize,
                ) {
                    Ok(data) => data,
                    Err(Status::PermissionDenied | Status::NotFound | Status::Invalid) => {
                        // A missing avatar must not trigger a tight refresh/download loop.
                        self.discard_avatar(r, f.file_id);
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                }
            }
        };
        if self.profile_changes(c) || self.home.avatar_version(r) != Some(&f.file_id) {
            return Ok(());
        }
        if let Some(photo) = media::pixels(&data, 192, true) {
            if downloaded {
                let _ = self.db.put(&k, &data);
            }
            self.avatars.insert(r, f.file_id.clone());
            self.notify.send(Event::Avatar(r, f.file_id, photo))
        } else {
            self.discard_avatar(r, f.file_id);
        }
        Ok(())
    }
    fn history_key(&self, r: Room) -> String {
        format!("{}.history.{}", self.db.id.uid, r)
    }
    fn refresh_members(&mut self, c: &mut Client, r: Room) -> Result<(), Status> {
        if r < 0 {
            if let R::ListMembers(m) =
                c.group(Method::ListMembers as i32, -r, &[], "", &[], "", &[], 0, 0)?
            {
                if self.profile_changes(c) {
                    return Ok(());
                }
                self.notify.send(Event::Members(r, m.members))
            }
            self.group_avatar(c, r)?;
        }
        Ok(())
    }
    fn group_avatar(&mut self, c: &mut Client, r: Room) -> Rpc {
        let Some(version) = self.home.avatar_version(r) else {
            return Ok(());
        };
        if self.avatars.get(&r).map(Vec::as_slice) == Some(version) {
            return Ok(());
        }
        let version = version.to_vec();
        let group = match c.group(Method::GetGroup as i32, -r, &[], "", &[], "", &[], 0, 0) {
            Ok(R::GetGroup(g)) => g,
            Ok(_) => return Err(Status::Protocol),
            Err(Status::PermissionDenied | Status::NotFound) => {
                self.discard_avatar(r, version);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        if self.profile_changes(c) {
            return Ok(());
        }
        if group
            .group
            .is_some_and(|g| g.group_id == -r && g.avatar_file_id == version)
        {
            if let Some(photo) = media::pixels(&group.avatar_jpeg, 192, true) {
                self.avatars.insert(r, version.clone());
                self.notify.send(Event::Avatar(r, version, photo));
                return Ok(());
            }
        }
        self.discard_avatar(r, version);
        Ok(())
    }
    fn history(&mut self, c: &mut Client, r: Room, cursor: &[u8]) -> Rpc {
        let method = Method::GetHistory as i32;
        let R::GetHistory(mut page) = (if r > 0 {
            c.direct(method, r, &[], "", cursor, &[], false, 0, 0)?
        } else {
            c.group(method, -r, &[], "", cursor, "", &[], 0, 0)?
        }) else {
            return Err(Status::Protocol);
        };
        if r > 0 {
            let deleted = c.deleted_messages(r)?;
            page.messages
                .retain(|m| deleted.binary_search(&message_id(m)).is_err());
        }
        if r > BOT {
            self.notify.send(Event::Missing(
                r,
                page.messages
                    .iter()
                    .map(|msg| (message_id(msg), security::missing(c, msg)))
                    .collect(),
            ));
        }
        let delivered: Vec<_> = page
            .messages
            .iter()
            .filter(|m| {
                m.sender_id == r
                    && m.my_receipt
                        .as_ref()
                        .is_some_and(|v| v.delivered_at.is_none())
            })
            .map(message_id)
            .collect();
        let stored = !cursor.is_empty() || self.db.put(&self.history_key(r), &page).is_ok();
        if r > BOT {
            for entry in c.delivery_records(r)? {
                let echoed = page.messages.iter().any(|m| {
                    m.sender_id == self.home.uid() && m.client_message_id == entry.operation
                });
                if stored && echoed {
                    c.acknowledge_delivery(&entry.operation)?;
                }
                let older = entry.state == rl::SendState::Sent
                    && cursor.is_empty()
                    && page
                        .messages
                        .first()
                        .is_some_and(|first| entry.message_id < message_id(first));
                if echoed || older {
                    self.notify.send(Event::Sent(entry.operation, true));
                }
            }
        }
        if cursor.is_empty() && r < 0 {
            self.home
                .group_tips
                .retain(|m| m.key.is_some_and(|k| k.conversation_id != -(r as i64)));
            if let Some(m) = page.messages.last() {
                self.home.group_tips.push(m.clone())
            }
            self.publish()
        }
        self.notify
            .send(Event::History(r, page, !cursor.is_empty()));
        for ids in delivered.chunks(32) {
            c.call(Q::ReportDelivered(rl::ReportDeliveredRequest {
                conversation_id: self.home.id(r),
                message_ids: ids.to_vec(),
            }))?;
        }
        Ok(())
    }
    fn patch(
        &mut self,
        c: &mut Client,
        r: Room,
        mask: i32,
        on: bool,
        hidden: i64,
        text: Option<&str>,
    ) -> Rpc {
        for _ in 0..3 {
            let state = self.home.dialog(r);
            let flags = if on { mask & 7 } else { 0 };
            let mask = match mask {
                ARCHIVE => ARCHIVE | PIN,
                HIDE => PIN | ARCHIVE,
                _ => mask,
            };
            let R::SyncDialogs(reply) = c.dialogs(r, state.revision, text, mask, flags, hidden)?
            else {
                return Err(Status::Protocol);
            };
            self.home.merge(reply.dialogs);
            if !reply.conflict {
                return Ok(());
            }
        }
        Err(Status::Unavailable)
    }

    fn command(&mut self, c: &mut Client, cmd: UserAction) -> Rpc {
        use UserAction::*;
        match cmd {
            Code(purpose, email) => {
                let code = match purpose {
                    Verification::Register => c.request_code(&email, &operation())?,
                    Verification::Reset => c.request_reset_code(&email, &operation())?,
                };
                self.notify.send(Event::Code(EmailChallenge {
                    purpose,
                    email,
                    id: code.challenge_id,
                    operation: operation(),
                    resend_at: Instant::now() + Duration::from_millis(code.resend_after_ms.into()),
                }));
                return Ok(());
            }
            Auth(email, password, code) => {
                if self.db.id.uid != 0 {
                    return Err(Status::Rejected);
                }
                if let Some((challenge, code)) = code {
                    if challenge.email != email {
                        return Err(Status::InvalidCode);
                    }
                    let id = &challenge.id;
                    let op = &challenge.operation;
                    match challenge.purpose {
                        Verification::Register => {
                            c.register(&email, &code, id, op, password.as_bytes())?;
                        }
                        Verification::Reset => {
                            c.reset_password(&email, &code, id, op, password.as_bytes())?;
                            self.notify.send(Event::PasswordReset(email));
                            return Ok(());
                        }
                    }
                }
                c.login(&email, password.as_bytes())?;
                self.db.sign_in(c).map_err(|_| Status::Unavailable)?;
                self.restore();
                self.resume_delivery(c)?;
                self.load_profile(c)?;
                self.sync(c, true, true)?;
                self.calls.watch(c)?;
                self.notify.send(Event::Online(true));
                return Ok(());
            }
            _ if self.db.id.uid == 0 => return Err(Status::Rejected),
            HistoryRequest(platform) => {
                let state = c.request_history(platform)?;
                self.update_security(state);
                self.notify.send(Event::HistoryRequested);
                return Ok(());
            }
            HistoryReview(ticket, approve) => {
                if approve && self.center.next.is_some() {
                    return Err(Status::Unavailable);
                }
                let state = c.review_history(&ticket, approve)?;
                if approve {
                    self.center.next = Some(*ticket);
                }
                self.update_security(state);
                return Ok(());
            }
            Find(query) => {
                let user = c.lookup_user(&query)?;
                if !self.profile_changes(c) {
                    self.notify.send(Event::Found(query, user));
                }
                return Ok(());
            }
            Contact(method, id, accept) => {
                c.contacts(method, id, &operation(), accept)?;
                if method == Method::DecideContact as i32 {
                    self.notify
                        .send(Event::Reviewed(Application::Friend(id), accept));
                }
            }
            Remark(peer, remark) => {
                if self.home.friend(peer).is_none() {
                    return Err(Status::PermissionDenied);
                }
                c.set_contact_remark(peer, &remark)?;
                // Publish the server-confirmed value without waiting for the notification round-trip.
                if let Some(contact) = self
                    .home
                    .contacts
                    .iter_mut()
                    .find(|entry| entry.peer.as_ref().is_some_and(|user| user.user_id == peer))
                {
                    contact.remark.clone_from(&remark);
                }
                self.publish();
                self.notify.send(Event::RemarkSaved(peer, remark));
                return Ok(());
            }
            Profile(_) => self.submit_edit(c)?,
            Create(name, about) => {
                let R::CreateGroup(g) = c.group(
                    Method::CreateGroup as i32,
                    0,
                    &operation(),
                    &name,
                    &[],
                    &about,
                    &[],
                    0,
                    0,
                )?
                else {
                    return Err(Status::Protocol);
                };
                let id = g.group.ok_or(Status::Protocol)?.group_id;
                self.sync(c, true, false)?;
                self.notify.send(Event::Open(-id));
                return Ok(());
            }
            Join(id) => {
                let R::JoinGroup(join) = c.group(
                    Method::JoinGroup as i32,
                    id,
                    &operation(),
                    "",
                    &[],
                    "",
                    &[],
                    0,
                    0,
                )?
                else {
                    return Err(Status::Protocol);
                };
                if join
                    .application
                    .is_some_and(|a| a.state() == rl::JoinState::Pending)
                {
                    self.notify.send(Event::Info("申请已提交，等待群主审批。"));
                    return Ok(());
                }
                self.sync(c, true, false)?;
                self.notify.send(Event::Open(-id));
                return Ok(());
            }
            Applications(r) => {
                let R::ListJoinApplications(page) = c.group(
                    Method::ListJoinApplications as i32,
                    -r,
                    &[],
                    "",
                    &[],
                    "",
                    &[],
                    0,
                    0,
                )?
                else {
                    return Err(Status::Protocol);
                };
                if !self.profile_changes(c) {
                    self.notify.send(Event::Applications(r, page.applications));
                }
                return Ok(());
            }
            DecideGroup(r, application, accept) => {
                c.group_with(
                    Method::DecideJoin as i32,
                    -r,
                    &operation(),
                    "",
                    &[],
                    "",
                    &[],
                    0,
                    0,
                    ripple_client_core::GroupOptions {
                        decision: Some((application, accept)),
                        ..Default::default()
                    },
                )?;
                self.notify
                    .send(Event::Reviewed(Application::Group(r, application), accept));
                self.notify.send(Event::Info(if accept {
                    "已同意入群申请。"
                } else {
                    "已拒绝入群申请。"
                }));
                self.refresh_members(c, r)?;
            }
            GroupEdit(r, name, path, policy) => {
                let change_avatar = path.is_some();
                let data = path
                    .map(|p| media::avatar(&p).ok_or(Status::Invalid))
                    .transpose()?
                    .unwrap_or_default();
                c.group_with(
                    Method::UpdateGroup as i32,
                    -r,
                    &operation(),
                    &name,
                    &[],
                    "",
                    &data,
                    0,
                    0,
                    ripple_client_core::GroupOptions {
                        change_avatar,
                        policy,
                        ..Default::default()
                    },
                )?;
                self.notify.send(Event::Info("群资料已更新。"));
                self.sync(c, true, true)?;
                self.refresh_members(c, r)?;
                return Ok(());
            }
            Leave(r, dissolve) => {
                let method = if dissolve {
                    Method::DissolveGroup
                } else {
                    Method::LeaveGroup
                };
                c.group(method as i32, -r, &operation(), "", &[], "", &[], 0, 0)?;
                self.room = 0;
                self.notify.send(Event::Open(0));
            }
            Open(r) => {
                if self.home.contact(r).is_some_and(|x| x.state != 2) {
                    return Ok(());
                }
                self.history(c, r, &[])?;
                self.refresh_members(c, r)?;
                return Ok(());
            }
            Older(r, cursor) => return self.history(c, r, &cursor),
            Read(r, ids) => {
                if r < 0 {
                    for row in ids.chunks(64) {
                        c.group_with(
                            Method::ReportRead as i32,
                            -r,
                            &[],
                            "",
                            &[],
                            "",
                            &[],
                            0,
                            0,
                            ripple_client_core::GroupOptions {
                                read_ids: row,
                                ..Default::default()
                            },
                        )?;
                    }
                    return Ok(());
                }
                for row in ids.chunks(32) {
                    c.direct(Method::ReportRead as i32, r, &[], "", &[], row, false, 0, 0)?;
                }
                return Ok(());
            }
            DismissDelivery(op) => return c.acknowledge_delivery(&op),
            Send(item) => {
                let method = Method::SendMessage as i32;
                if let Some(data) = &item.media {
                    media::send(c, item.room, &item.op, data)?;
                } else if item.room < 0 {
                    c.group(method, -item.room, &item.op, &item.text, &[], "", &[], 0, 0)?;
                } else {
                    c.direct(
                        method,
                        item.room,
                        &item.op,
                        &item.text,
                        &[],
                        &[],
                        false,
                        0,
                        0,
                    )?;
                }
                if item.room > BOT {
                    self.deliveries(c)?;
                } else {
                    self.notify.send(Event::Sent(item.op, true));
                }
                if item.room == self.room {
                    if let Err(e) = self.history(c, item.room, &[]) {
                        self.notify.send(Event::Info(message(e)))
                    }
                }
                return Ok(());
            }
            Patch(r, mask, on, through) => {
                let draft = if mask == HIDE { Some("") } else { None };
                self.patch(c, r, mask, on, through, draft)?;
                if mask == HIDE {
                    self.home.unsynced.remove(&r);
                    self.drafts.0.remove(&r);
                    if self.room == r {
                        self.room = 0;
                        self.notify.send(Event::Open(0));
                    }
                }
                self.publish();
                return Ok(());
            }
            Delete(r, id, all) => {
                c.direct(
                    Method::DeleteMessages as i32,
                    r,
                    &operation(),
                    "",
                    &[],
                    &[id],
                    all,
                    0,
                    0,
                )?;
            }
            Clear(r, id) => {
                c.direct(
                    Method::ClearPrivateHistory as i32,
                    r,
                    &operation(),
                    "",
                    &[],
                    &[id],
                    true,
                    0,
                    0,
                )?;
            }
            Download(key, file, save, id) => {
                // Promote a visible transfer when the user opens it before the poster is ready.
                while self
                    .thumbnail
                    .as_ref()
                    .is_some_and(|job| job.key == key && job.file == file)
                {
                    self.advance_thumbnail(c)?;
                }
                let data = if let Some(bytes) = self.originals.get(key, &file) {
                    bytes
                } else {
                    let bytes = c.download(
                        Source::Message(key),
                        &file.file_id,
                        &file.sha256,
                        file.size_bytes as usize,
                    )?;
                    self.originals.insert(key, file.clone(), bytes)
                };
                if let Some(path) = save {
                    media::save(&data, &file.mime_type, &path)?;
                    self.notify.send(Event::Info("附件已保存。"))
                } else {
                    self.preview(id, media::preview(data, &file.mime_type));
                }
                return Ok(());
            }
            Sync => {
                // Activation checks current access and versions. Only revocation clears the view first.
                self.load_profile(c)?;
                self.sync(c, true, true)?;
                self.refresh_members(c, self.room)?;
                self.notify.send(Event::Online(true));
                return Ok(());
            }
            _ => return Ok(()),
        }
        self.sync(c, true, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_refresh_only_schedules_missing_or_changed_avatars() {
        let mut home = Snapshot {
            me: Some(rl::User {
                user_id: 10,
                avatar_file_id: vec![1],
                ..Default::default()
            }),
            contacts: vec![rl::Contact {
                peer: Some(rl::User {
                    user_id: 11,
                    avatar_file_id: vec![2],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            groups: vec![rl::Group {
                group_id: 12,
                avatar_file_id: vec![3],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut cached = HashMap::from([(10, vec![1]), (11, vec![2]), (-12, vec![3])]);
        assert_eq!(avatar_changes(&home, &mut cached), Default::default());
        home.me.as_mut().unwrap().avatar_file_id = vec![4];
        home.groups[0].avatar_file_id = vec![5];
        let peer = home.contacts.pop().unwrap();
        let (jobs, removed) = avatar_changes(&home, &mut cached);
        assert_eq!(jobs, [10, -12]);
        assert_eq!(removed, [11]);
        assert_eq!(cached[&10], [1]);
        home.contacts.push(peer);
        home.me.as_mut().unwrap().avatar_file_id.clear();
        cached.insert(-12, vec![5]);
        let (jobs, removed) = avatar_changes(&home, &mut cached);
        assert_eq!(jobs, [11]);
        assert_eq!(removed, [10]);
    }

    #[test]
    fn deferred_room_does_not_block_another_draft() {
        let now = Instant::now();
        let mut drafts = DraftSchedule::default();
        drafts.edited(1, now);
        drafts.edited(-2, now);
        drafts.defer(1, now);
        assert_eq!(drafts.next(now), Some((-2, Duration::from_millis(1100))));
        assert_eq!(
            drafts.next(now + Duration::from_secs(2)),
            Some((-2, Duration::ZERO))
        );
        drafts.0.remove(&-2);
        assert_eq!(drafts.next(now), Some((1, Duration::from_secs(30))));
        drafts.edited(1, now);
        assert_eq!(drafts.next(now), Some((1, Duration::from_millis(1100))));
    }

    #[test]
    fn closing_bridge_drains_writes_before_drop_returns() {
        let (tx, requests) = channel();
        let (ack, done) = channel();
        let worker = std::thread::spawn(move || {
            let draft = requests.recv().unwrap();
            let last = requests.recv().unwrap();
            if matches!(draft, UserAction::Draft(1, _)) && matches!(last, UserAction::Quit) {
                ack.send(()).unwrap();
            }
        });
        let bridge = Bridge {
            tx,
            notify: Notifier {
                hwnd: 0,
                events: channel().0,
            },
            events: channel().1,
            wake: Default::default(),
            worker: Some(worker),
        };
        bridge.send(UserAction::Draft(1, String::new()));
        drop(bridge);
        assert!(done.try_recv().is_ok());
    }
}
