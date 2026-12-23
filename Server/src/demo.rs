//! A connection-bound, disposable demo. No production mail, account, or storage services are used.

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
use uuid::Uuid;

use crate::rpc::unix_millis;

#[cfg(test)]
mod tests;

const CODE_TTL: Duration = Duration::from_secs(75);
const COOLDOWN: Duration = Duration::from_secs(5);
const MAX_MESSAGES: usize = 4096;

#[derive(Clone, Default)]
pub(crate) struct Server(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    last_sent: [Option<Instant>; 2],
    sessions: HashMap<(usize, i32), Uuid>,
    messages: Vec<pb::ChatMessage>,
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
    pub(crate) platform: i32,
    challenge: Option<Challenge>,
    identity: Option<(usize, Uuid)>,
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
            platform: 0,
            challenge: None,
            identity: None,
        }
    }

    pub(crate) fn request(&mut self, request: Request) -> Result<Response, ErrorCode> {
        let mut state = self.server.0.lock().map_err(|_| ErrorCode::Internal)?;
        if let Some((index, session_id)) = self.identity {
            let key = (index, self.platform);
            if state.sessions.get(&key) != Some(&session_id) {
                return Err(ErrorCode::SessionReplaced);
            }
            return match request {
                Request::Logout(_) => {
                    state.sessions.remove(&key);
                    self.identity = None;
                    Ok(Response::Logout(pb::LogoutResponse {}))
                }
                Request::SendMessage(input) => state.send(USERS[index].id, input),
                Request::GetUpdates(input) => state.updates(input),
                _ => Err(ErrorCode::UnsupportedMethod),
            };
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
                let id = Uuid::new_v4();
                let user = USERS[challenge.account];
                state
                    .sessions
                    .insert((challenge.account, self.platform), id);
                self.identity = Some((challenge.account, id));
                // This demo authenticates only the current TLS connection. No reusable bearer token is issued.
                Ok(Response::Login(pb::LoginResponse {
                    registered: false,
                    session: Some(pb::Session {
                        session_id: id.as_bytes().to_vec(),
                        account: Some(pb::Account {
                            email: user.email.into(),
                            profile: Some(pb::User {
                                user_id: user.id,
                                nickname: user.name.into(),
                                revision: 1,
                                ..Default::default()
                            }),
                        }),
                        ..Default::default()
                    }),
                }))
            }
            Request::SendMessage(_) | Request::GetUpdates(_) => Err(ErrorCode::Unauthenticated),
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }
}

impl State {
    fn send(
        &mut self,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<Response, ErrorCode> {
        if input.conversation_id != CHAT_ID || !valid_id(&input.client_message_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let Some(pb::message_body::Content::Text(text)) =
            input.body.as_ref().and_then(|body| body.content.as_ref())
        else {
            return Err(ErrorCode::InvalidArgument);
        };
        if text.text.trim().is_empty()
            || text.text.len() > MAX_TEXT_BYTES
            || text.text.chars().any(char::is_control)
            || !text.mentions.is_empty()
        {
            return Err(ErrorCode::InvalidArgument);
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
        let events = self.messages[start..end]
            .iter()
            .enumerate()
            .map(|(i, message)| pb::SyncEvent {
                sync_seq: (start + i + 1) as i64,
                update: Some(pb::sync_event::Update::Message(Box::new(message.clone()))),
            })
            .collect();
        Ok(Response::GetUpdates(pb::GetUpdatesResponse {
            events,
            through_seq: self.messages.len() as i64,
            has_more: end < self.messages.len(),
        }))
    }
}
