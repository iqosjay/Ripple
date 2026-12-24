//! A disposable, in-memory demo. No production mail, account, or storage services are used.

use std::{
    collections::HashMap,
    io::{self, IsTerminal, Write},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ripple_wire::{
    demo::{CHAT_ID, MAX_TEXT_BYTES, USERS},
    pb::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
};
use tokio::sync::watch;
use uuid::Uuid;

use crate::rpc::unix_millis;
use session::Session;

mod session;
#[cfg(test)]
mod tests;
mod transfer;

const CODE_TTL: Duration = Duration::from_secs(75);
const COOLDOWN: Duration = Duration::from_secs(5);
const MAX_MESSAGES: usize = 4096;

#[derive(Clone, Default)]
pub(crate) struct Server(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    last_sent: [Option<Instant>; 2],
    sessions: HashMap<(usize, i32), Session>,
    messages: Vec<pb::ChatMessage>,
    transfers: transfer::Transfers,
    // A single high-water mark per chat bounds notification memory even for slow readers.
    latest: watch::Sender<usize>,
}

struct Subscription {
    latest: watch::Receiver<usize>,
    cursor: usize,
}

struct Challenge {
    account: usize,
    id: Uuid,
    code: String,
    deadline: Instant,
    attempts: u8,
}

pub(crate) struct Client {
    server: Server,
    pub(crate) device: pb::Device,
    challenge: Option<Challenge>,
    identity: Option<(usize, Vec<u8>)>,
    pub(crate) push_enabled: bool,
    subscription: Option<Subscription>,
}

#[cfg(windows)]
fn stderr_is_pipe() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_PIPE};
    // SAFETY: GetFileType borrows the live standard error handle for this call only.
    unsafe { GetFileType(io::stderr().as_raw_handle()) == FILE_TYPE_PIPE }
}

#[cfg(not(windows))]
fn stderr_is_pipe() -> bool {
    false
}

impl Server {
    pub(crate) fn start() -> io::Result<Self> {
        let test_pipe =
            std::env::var("RIPPLE_DEMO_ALLOW_PIPE").as_deref() == Ok("1") && stderr_is_pipe();
        if !io::stderr().is_terminal() && !test_pipe {
            return Err(io::Error::other(
                "Demo requires an interactive server console. Do not redirect stderr.",
            ));
        }
        Ok(Self::default())
    }
}

fn valid_id(bytes: &[u8]) -> bool {
    bytes.len() == 16 && bytes[6] >> 4 == 4 && bytes[8] >> 6 == 2
}

fn random_code() -> Result<String, ErrorCode> {
    loop {
        let value = getrandom::u32().map_err(|_| ErrorCode::Internal)? & 0x000f_ffff;
        if value < 1_000_000 {
            return Ok(format!("{value:06}"));
        }
    }
}

impl Client {
    pub(crate) fn new(server: Server) -> Self {
        Self {
            server,
            device: pb::Device::default(),
            challenge: None,
            identity: None,
            push_enabled: false,
            subscription: None,
        }
    }

    pub(crate) async fn next_event(&mut self) -> io::Result<pb::SyncEvent> {
        let (Some((index, session_id)), Some(sub)) = (&self.identity, &mut self.subscription)
        else {
            return std::future::pending().await;
        };
        let cursor = sub.cursor;
        sub.latest
            .wait_for(|&count| count > cursor)
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        // Check the live session under the same lock that protects the message log. A queued
        // notification conveys no authority to read after replacement, expiry or logout.
        let event = {
            let state = self
                .server
                .0
                .lock()
                .map_err(|_| io::Error::other("demo lock failed"))?;
            state
                .sessions
                .get(&(*index, self.device.platform))
                .filter(|session| {
                    session.current.session_id == *session_id && !session.access_expired()
                })
                .map(|_| state.event(cursor))
        };
        let Some(event) = event else {
            // The next request will either renew access or return an explicit auth error.
            return std::future::pending().await;
        };
        sub.cursor += 1;
        Ok(event)
    }

    pub(crate) fn request(&mut self, request: Request) -> Result<Response, ErrorCode> {
        let mut state = self.server.0.lock().map_err(|_| ErrorCode::Internal)?;
        if let Some((index, session_id)) = &self.identity {
            let index = *index;
            let key = (index, self.device.platform);
            let session = state
                .sessions
                .get(&key)
                .filter(|session| session.current.session_id == *session_id)
                .ok_or(ErrorCode::SessionReplaced)?;
            match request {
                Request::Logout(_) => {
                    state.sessions.remove(&key);
                    self.identity = None;
                    self.subscription = None;
                    return Ok(Response::Logout(pb::LogoutResponse {}));
                }
                Request::ResumeSession(_) | Request::RefreshSession(_) => {}
                _ if session.access_expired() => return Err(ErrorCode::Unauthenticated),
                Request::SendMessage(input) => return state.send(USERS[index].id, input),
                Request::GetUpdates(input) => return state.updates(input),
                Request::BeginUpload(input) => {
                    return state.transfers.begin(USERS[index].id, input)
                }
                Request::UploadChunk(input) => {
                    return state.transfers.append(USERS[index].id, input)
                }
                Request::GetUpload(input) => {
                    return state.transfers.progress(USERS[index].id, input)
                }
                Request::FinishUpload(input) => {
                    return state.transfers.finish(USERS[index].id, input)
                }
                Request::CancelUpload(input) => {
                    return state.transfers.cancel(USERS[index].id, input)
                }
                Request::DownloadChunk(input) => return state.download(USERS[index].id, input),
                _ => return Err(ErrorCode::UnsupportedMethod),
            }
        }
        match request {
            Request::SendEmailCode(input) => {
                if !valid_id(&input.operation_id) {
                    return Err(ErrorCode::InvalidArgument);
                }
                let index = USERS
                    .iter()
                    .position(|user| user.email.eq_ignore_ascii_case(&input.email))
                    .ok_or(ErrorCode::InvalidArgument)?;
                if state.last_sent[index].is_some_and(|last| last.elapsed() < COOLDOWN) {
                    return Err(ErrorCode::RateLimited);
                }
                let id = Uuid::new_v4();
                let code = random_code()?;
                state.last_sent[index] = Some(Instant::now());
                drop(state);
                writeln!(
                    io::stderr().lock(),
                    "[demo] {} verification code: {code}",
                    USERS[index].name
                )
                .map_err(|_| ErrorCode::Unavailable)?;
                self.challenge = Some(Challenge {
                    account: index,
                    id,
                    code,
                    deadline: Instant::now() + CODE_TTL,
                    attempts: 3,
                });
                Ok(Response::SendEmailCode(pb::SendEmailCodeResponse {
                    challenge_id: id.as_bytes().to_vec(),
                    expires_at: unix_millis() + CODE_TTL.as_millis() as i64,
                    resend_after_ms: COOLDOWN.as_millis() as u32,
                }))
            }
            Request::Login(input) => {
                if !valid_id(&input.operation_id) {
                    return Err(ErrorCode::InvalidArgument);
                }
                let mut challenge = self.challenge.take().ok_or(ErrorCode::InvalidCode)?;
                if challenge.deadline <= Instant::now()
                    || challenge.id.as_bytes().as_slice() != input.challenge_id
                {
                    return Err(ErrorCode::InvalidCode);
                }
                if input.code != challenge.code {
                    challenge.attempts -= 1;
                    if challenge.attempts > 0 {
                        self.challenge = Some(challenge);
                    }
                    return Err(ErrorCode::InvalidCode);
                }
                let session = Session::new(self.device.clone(), challenge.account)?;
                let current = session.current.clone();
                self.identity = Some((challenge.account, current.session_id.clone()));
                self.subscription = self.push_enabled.then(|| state.subscribe());
                state
                    .sessions
                    .insert((challenge.account, self.device.platform), session);
                Ok(Response::Login(pb::LoginResponse {
                    registered: false,
                    session: Some(current),
                }))
            }
            Request::ResumeSession(_) | Request::RefreshSession(_)
                if self.device.platform() == pb::Platform::Android =>
            {
                let account = self.identity.as_ref().map(|(index, _)| *index);
                let (index, session) = state.recover(&self.device, account, &request)?;
                self.identity = Some((index, session.session_id.clone()));
                self.challenge = None;
                let response = if matches!(request, Request::ResumeSession(_)) {
                    Response::ResumeSession(pb::ResumeSessionResponse {
                        account: session.account.clone(),
                        session_id: session.session_id.clone(),
                    })
                } else {
                    Response::RefreshSession(pb::RefreshSessionResponse {
                        session: Some(session.clone()),
                    })
                };
                if self.push_enabled && self.subscription.is_none() {
                    self.subscription = Some(state.subscribe());
                }
                Ok(response)
            }
            Request::SendMessage(_)
            | Request::GetUpdates(_)
            | Request::BeginUpload(_)
            | Request::UploadChunk(_)
            | Request::GetUpload(_)
            | Request::FinishUpload(_)
            | Request::CancelUpload(_)
            | Request::DownloadChunk(_) => Err(ErrorCode::Unauthenticated),
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }
}

impl State {
    fn subscribe(&self) -> Subscription {
        // The client pulls earlier history with GetUpdates. Capture the boundary atomically with login.
        Subscription {
            latest: self.latest.subscribe(),
            cursor: self.messages.len(),
        }
    }

    fn event(&self, index: usize) -> pb::SyncEvent {
        pb::SyncEvent {
            sync_seq: (index + 1) as i64,
            update: Some(pb::sync_event::Update::Message(Box::new(
                self.messages[index].clone(),
            ))),
        }
    }

    fn send(
        &mut self,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<Response, ErrorCode> {
        if input.conversation_id != CHAT_ID || !valid_id(&input.client_message_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let content = input
            .body
            .as_ref()
            .and_then(|body| body.content.as_ref())
            .ok_or(ErrorCode::InvalidArgument)?;
        if let pb::message_body::Content::Text(text) = content {
            if text.text.trim().is_empty()
                || text.text.len() > MAX_TEXT_BYTES
                || text.text.chars().any(char::is_control)
                || !text.mentions.is_empty()
            {
                return Err(ErrorCode::InvalidArgument);
            }
        } else {
            self.transfers.validate_media(sender_id, content)?;
        }
        let existing = self
            .messages
            .iter()
            .find(|m| m.sender_id == sender_id && m.client_message_id == input.client_message_id);
        if let Some(message) = existing {
            if input.body != message.body {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok(Response::SendMessage(pb::SendMessageResponse {
                key: message.key,
                created_at: message.created_at,
            }));
        }
        if self.messages.len() >= MAX_MESSAGES {
            return Err(ErrorCode::Unavailable);
        }
        let key = Some(pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: self.messages.len() as i64 + 1,
        });
        let created_at = unix_millis();
        self.messages.push(pb::ChatMessage {
            key,
            sender_id,
            created_at,
            client_message_id: input.client_message_id,
            body: input.body,
            ..Default::default()
        });
        self.latest.send_replace(self.messages.len());
        Ok(Response::SendMessage(pb::SendMessageResponse {
            key,
            created_at,
        }))
    }

    fn updates(&self, input: pb::GetUpdatesRequest) -> Result<Response, ErrorCode> {
        if !(0..=self.messages.len() as i64).contains(&input.after_seq) || input.limit > 256 {
            return Err(ErrorCode::InvalidArgument);
        }
        let start = input.after_seq as usize;
        let limit = if input.limit == 0 {
            50
        } else {
            input.limit.min(128) as usize
        };
        let end = self.messages.len().min(start + limit);
        let events = (start..end).map(|index| self.event(index)).collect();
        Ok(Response::GetUpdates(pb::GetUpdatesResponse {
            events,
            through_seq: self.messages.len() as i64,
            has_more: end < self.messages.len(),
        }))
    }
}
