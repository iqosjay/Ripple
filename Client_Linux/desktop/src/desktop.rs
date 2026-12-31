//! A single worker owns TLS and the vault. Only the GTK child pipes carry UI state.
mod auth;
mod chat;
mod contacts;
mod ipc;
mod security;

use auth::Endpoint;
use ipc::{emit, Request};
use ripple_cli::{desktop_media, DesktopVault};
use ripple_client_core::{
    operation,
    rl::{self, response::Payload as Reply, Method},
    Client, Signal, Status,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        mpsc::{Receiver, RecvTimeoutError, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

type Result<T = ()> = std::result::Result<T, Status>;
type Wake = Arc<Mutex<Option<Signal>>>;

#[derive(Default)]
struct Session {
    room: i32,
    home: Value,
    dialogs: HashMap<i32, rl::DialogState>,
    revision: i64,
    names: HashMap<i32, String>,
    members: HashMap<i32, String>,
    avatars: HashMap<i32, Vec<u8>>,
    photos: VecDeque<contacts::Portrait>,
    history: chat::History,
    tips: HashMap<i32, rl::ChatMessage>,
    group_jobs: VecDeque<i32>,
    dirty: bool,
    reload: bool,
    catch_up: bool,
    security: security::Security,
}

pub fn run() {
    let Ok(endpoint) = Endpoint::load() else {
        return ipc::auth("login", "测试地址或证书无效。");
    };
    let Ok(mut vault) = DesktopVault::open(endpoint.address, &endpoint.ca) else {
        return ipc::auth(
            "login",
            "无法打开本机凭据，请检查目录权限或是否已启动另一个涟音桌面版。",
        );
    };
    let wake = Wake::default();
    let commands = ipc::reader(wake.clone());
    let mut state = Session::default();
    let mut challenge = None;
    let mut client: Option<Client> = None;
    let mut retry = Duration::from_secs(1);
    let mut deadline = Instant::now();
    let mut updated = Instant::now();
    let mut pending = None;
    let mut last_notice = None;
    ipc::auth(
        if vault.owner().is_some() {
            "resuming"
        } else {
            "login"
        },
        "",
    );
    loop {
        let command = match next(
            &commands,
            &mut pending,
            vault.owner().is_some(),
            client.is_some(),
            deadline,
        ) {
            Ok(v) => v,
            Err(_) => break,
        };
        let op = command.as_ref().map_or("", Request::op);
        if op == "quit" {
            command.unwrap().reply(Ok(json!({})));
            break;
        }
        // Skip offline edits, but route live RPC failures through normal session recovery.
        if op == "typing" && client.as_ref().is_none_or(|c| c.user_id() <= 1) {
            command.unwrap().reply(Ok(json!({})));
            continue;
        }
        if op == "logout" {
            let result = if vault.forget().is_ok() {
                state = Session::default();
                challenge = None;
                *wake.lock().unwrap() = None;
                ipc::auth("login", "");
                if let Some(mut c) = client.take() {
                    let _ = c.logout();
                }
                Ok(json!({}))
            } else {
                Err(Status::Unavailable)
            };
            command.unwrap().reply(result);
            continue;
        }
        if client.is_none() {
            match endpoint.connect(&mut vault) {
                Ok(c) => {
                    *wake.lock().unwrap() = Some(c.signal());
                    if c.user_id() > 0 {
                        ipc::auth("ready", "");
                        state.dirty = true;
                        state.reload = true;
                        state.catch_up = true;
                    }
                    client = Some(c);
                    retry = Duration::from_secs(1);
                }
                Err(error) => {
                    if error == Status::Rejected && vault.owner().is_some() {
                        state = Session::default();
                        if vault.forget().is_err() {
                            return ipc::auth("login", "无法清理已失效的本机凭据。");
                        }
                        ipc::auth("login", "登录已失效，请重新登录。");
                    } else if vault.owner().is_some() {
                        deadline = Instant::now() + retry;
                        retry = (retry * 2).min(Duration::from_secs(30));
                        ipc::auth("offline", ipc::error(error));
                    }
                    if let Some(cmd) = command {
                        cmd.reply(Err(error));
                    }
                    continue;
                }
            }
        }
        let c = client.as_mut().unwrap();
        let result = if let Some(cmd) = command.as_ref() {
            let reply = if c.user_id() == 0 {
                auth::handle(c, cmd, &mut vault, &mut challenge).inspect(|_| {
                    if c.user_id() > 0 {
                        ipc::auth("ready", "");
                        state.dirty = true;
                        state.catch_up = true;
                    }
                })
            } else {
                state.handle(c, cmd)
            };
            let result = reply.as_ref().map(|_| ()).map_err(|e| *e);
            cmd.reply(reply);
            result
        } else {
            state.idle(c, &mut updated)
        };
        emit_actions(c);
        if let Err(e) = result {
            if matches!(
                e,
                Status::Io | Status::Tls | Status::Timeout | Status::Rejected | Status::Protocol
            ) || (c.user_id() != 0 && vault.owner().is_none())
            {
                client = None;
                state.security.disconnected();
                if state.room > 1 {
                    state.history = chat::History::default();
                }
                *wake.lock().unwrap() = None;
                if vault.owner().is_some() {
                    ipc::auth("offline", ipc::error(e));
                    deadline = Instant::now() + Duration::from_millis(500);
                }
            } else if op.is_empty() {
                // A failed background request has no associated GTK action for error feedback.
                if last_notice != Some(e) {
                    emit(json!({"event":"notice","error":ipc::error(e)}));
                    last_notice = Some(e);
                }
                state.dirty = true;
                state.reload = true;
                let delay = Duration::from_millis(u64::from(c.retry_after_ms()).clamp(1500, 30000));
                match commands.recv_timeout(delay) {
                    Ok(r) => pending = Some(r),
                    Err(RecvTimeoutError::Disconnected) => break,
                    _ => {}
                }
            }
        } else if op.is_empty() && !state.dirty && !state.reload {
            last_notice = None;
        }
    }
}

fn emit_actions(c: &mut Client) {
    for update in c.take_chat_actions() {
        emit(json!({"event":"chat_action", "room":update.peer_id,
                    "action":update.action as i32, "remaining_ms":update.remaining_ms}));
    }
}

fn next(
    rx: &Receiver<Request>,
    pending: &mut Option<Request>,
    signed: bool,
    connected: bool,
    deadline: Instant,
) -> std::result::Result<Option<Request>, ()> {
    if let Some(cmd) = pending.take() {
        return Ok(Some(cmd));
    }
    if !signed {
        return rx.recv().map(Some).map_err(|_| ());
    }
    if !connected && deadline > Instant::now() {
        return match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(cmd) => Ok(Some(cmd)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(_) => Err(()),
        };
    }
    match rx.try_recv() {
        Ok(cmd) => Ok(Some(cmd)),
        Err(TryRecvError::Empty) => Ok(None),
        Err(_) => Err(()),
    }
}

impl Session {
    fn handle(&mut self, c: &mut Client, cmd: &Request) -> Result<Value> {
        match cmd.op() {
            "sync" => {
                self.dirty = true;
                self.reload = true;
                self.catch_up = true;
            }
            "security_refresh" | "history_request" | "history_review" => {
                self.security_action(c, cmd)?;
            }
            "typing" => {
                let peer = cmd.int("room")?;
                let active = cmd.0["active"].as_bool().ok_or(Status::Invalid)?;
                if self.room == peer
                    && peer > 1
                    && (!active || cmd.1.elapsed() < Duration::from_secs(3))
                {
                    let action = if active {
                        rl::ChatAction::Typing
                    } else {
                        rl::ChatAction::Idle
                    };
                    c.set_chat_action(peer, action)?;
                }
            }
            "open" | "older" | "send" | "attach" | "download" | "read" | "draft" => {
                self.chat(c, cmd)?;
            }
            _ => return self.social(c, cmd),
        }
        Ok(json!({}))
    }

    fn idle(&mut self, c: &mut Client, updated: &mut Instant) -> Result {
        let periodic = updated.elapsed() >= Duration::from_secs(30);
        let mut inbox = c.take_inbox_change();
        if self.catch_up || inbox || periodic {
            c.poll_current()?;
            self.catch_up = false;
            inbox |= c.take_inbox_change();
        }
        let groups = c.take_group_change();
        let changes = c.take_profile_changes();
        if changes.access_changed {
            self.invalidate_profiles();
        }
        let changed = inbox || groups || !changes.is_empty() || periodic;
        if self.dirty || changed {
            self.dirty = false;
            self.refresh(
                c,
                groups || periodic || !changes.is_empty() || self.home.is_null(),
            )?;
            if inbox || periodic || self.security.uninitialized() {
                self.security_refresh(c)?;
            }
            self.reload = self.room != 0 && (self.reload || changed);
            *updated = Instant::now();
        } else if self.reload && self.room != 0 {
            self.reload = false;
            match self.history(c, false) {
                Err(Status::PermissionDenied | Status::NotFound) => {
                    emit(json!({"event":"closed","room":self.room}));
                    self.close();
                    self.dirty = true;
                    emit(json!({"event":"notice","error":"无法查看该会话，请确认当前访问权限。"}));
                }
                result => result?,
            }
        } else if self.security.uploading() {
            self.security_batch(c)?;
        } else if let Some(photo) = self.photos.pop_front() {
            // A stale file reference is independent of the active conversation.
            match self.portrait(c, photo) {
                Err(Status::PermissionDenied | Status::NotFound | Status::Invalid) => {}
                result => result?,
            }
        } else if let Some(room) = self.group_jobs.pop_front() {
            match self.group_tip(c, room) {
                Err(Status::PermissionDenied | Status::NotFound) => {
                    self.tips.remove(&room);
                    self.dirty = true;
                }
                result => result?,
            }
        } else {
            c.await_current(4000)?;
        }
        Ok(())
    }
}
