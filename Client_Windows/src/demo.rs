use std::{
    io::{self, BufRead, IsTerminal, Write},
    time::Duration,
};

use ripple_wire::{
    demo::{User, CHAT_ID, MAX_TEXT_BYTES, USERS},
    pb::{self, frame::Packet, request::Payload as Request, response::Payload as Response, Method},
    write_frame, VERSION,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc,
    time::{interval, timeout, MissedTickBehavior},
};
use uuid::Uuid;

use crate::probe::expect_reply;

fn new_id() -> Vec<u8> {
    Uuid::new_v4().as_bytes().to_vec()
}

fn unexpected() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unexpected demo response")
}

struct Client<'a, S> {
    stream: &'a mut S,
    next_id: u64,
    cursor: i64,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Client<'_, S> {
    async fn call(&mut self, method: Method, payload: Request) -> io::Result<Response> {
        let request_id = self.next_id;
        self.next_id += 1;
        let frame = pb::Frame {
            version: VERSION,
            request_id,
            r#type: pb::PacketType::Request as i32,
            method: method as i32,
            packet: Some(Packet::Request(pb::Request {
                payload: Some(payload),
            })),
        };
        let reply = timeout(Duration::from_secs(15), async {
            write_frame(self.stream, &frame).await?;
            expect_reply(self.stream, request_id, method).await
        })
        .await??;
        let Packet::Response(response) = reply else {
            return Err(unexpected());
        };
        match response.payload.ok_or_else(unexpected)? {
            Response::Error(error) if error.code() != pb::ErrorCode::InvalidCode => {
                let reason = match error.code() {
                    pb::ErrorCode::UnsupportedMethod => "start the server with --demo",
                    pb::ErrorCode::SessionReplaced => "this account signed in on another client",
                    pb::ErrorCode::RateLimited => {
                        "wait five seconds before requesting another code"
                    }
                    _ => error.code().as_str_name(),
                };
                Err(io::Error::other(reason))
            }
            payload => Ok(payload),
        }
    }

    async fn sign_in(&mut self, user: User) -> io::Result<()> {
        let request = pb::SendEmailCodeRequest {
            operation_id: new_id(),
            email: user.email.into(),
        };
        let Response::SendEmailCode(challenge) = self
            .call(Method::SendEmailCode, Request::SendEmailCode(request))
            .await?
        else {
            return Err(unexpected());
        };
        println!(
            "Read the temporary code for {} in the demo server window (75 seconds).",
            user.name
        );
        for _ in 0..3 {
            print!("Verification code: ");
            io::stdout().flush()?;
            let code = if io::stdin().is_terminal() {
                rpassword::read_password()?
            } else {
                let mut line = String::new();
                if io::stdin().read_line(&mut line)? == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "no verification code provided",
                    ));
                }
                line
            };
            let request = pb::LoginRequest {
                operation_id: new_id(),
                challenge_id: challenge.challenge_id.clone(),
                code: code.trim().into(),
            };
            match self.call(Method::Login, Request::Login(request)).await? {
                Response::Login(result) => {
                    let profile = result
                        .session
                        .and_then(|s| s.account)
                        .and_then(|a| a.profile)
                        .ok_or_else(unexpected)?;
                    if profile.user_id != user.id || profile.nickname != user.name {
                        return Err(unexpected());
                    }
                    println!("Logged in as {} ({})", profile.nickname, profile.user_id);
                    return Ok(());
                }
                Response::Error(_) => eprintln!("Invalid or expired code."),
                _ => return Err(unexpected()),
            }
        }
        Err(io::Error::other("verification attempts exhausted"))
    }

    async fn send(&mut self, text: String) -> io::Result<()> {
        let request = pb::SendMessageRequest {
            conversation_id: CHAT_ID,
            client_message_id: new_id(),
            body: Some(pb::MessageBody {
                content: Some(pb::message_body::Content::Text(pb::TextContent {
                    text,
                    mentions: Vec::new(),
                })),
            }),
        };
        match self
            .call(Method::SendMessage, Request::SendMessage(request))
            .await?
        {
            Response::SendMessage(sent)
                if sent
                    .key
                    .is_some_and(|key| key.conversation_id == CHAT_ID && key.message_id > 0) =>
            {
                Ok(())
            }
            _ => Err(unexpected()),
        }
    }

    async fn poll(&mut self) -> io::Result<()> {
        let request = pb::GetUpdatesRequest {
            after_seq: self.cursor,
            limit: 64,
        };
        let Response::GetUpdates(page) = self
            .call(Method::GetUpdates, Request::GetUpdates(request))
            .await?
        else {
            return Err(unexpected());
        };
        for event in page.events {
            let Some(pb::sync_event::Update::Message(message)) = event.update else {
                return Err(unexpected());
            };
            if event.sync_seq != self.cursor + 1
                || message.key.is_none_or(|key| key.conversation_id != CHAT_ID)
            {
                return Err(unexpected());
            }
            let user = USERS
                .iter()
                .find(|u| u.id == message.sender_id)
                .ok_or_else(unexpected)?;
            let Some(pb::message_body::Content::Text(content)) =
                message.body.and_then(|body| body.content)
            else {
                return Err(unexpected());
            };
            if content.text.chars().any(char::is_control) {
                return Err(unexpected());
            }
            println!("{}: {}", user.name, content.text);
            self.cursor = event.sync_seq;
        }
        Ok(())
    }
}

pub(crate) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    account: &str,
) -> io::Result<()> {
    let index = USERS
        .iter()
        .position(|u| u.name.eq_ignore_ascii_case(account))
        .ok_or_else(unexpected)?;
    // Hello and Ping already consumed IDs 1 and 2.
    let mut client = Client {
        stream,
        next_id: 3,
        cursor: 0,
    };
    client.sign_in(USERS[index]).await?;
    println!(
        "Chat with {}. Enter a message or /quit. Demo messages disappear on server restart.",
        USERS[1 - index].name
    );

    // A detached reader lets the network loop exit on Ctrl+C or a lost session, even mid-line.
    let (tx, mut rx) = mpsc::channel(8);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    let mut timer = interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            _ = timer.tick() => client.poll().await?,
            input = rx.recv() => {
                let Some(line) = input else { break };
                let text = line?;
                if text.trim() == "/quit" {
                    break;
                }
                if text.trim().is_empty() {
                    continue;
                }
                if text.len() > MAX_TEXT_BYTES || text.chars().any(char::is_control) {
                    eprintln!("Use a single text line of at most {MAX_TEXT_BYTES} UTF-8 bytes.");
                    continue;
                }
                client.send(text).await?;
                client.poll().await?;
            }
        }
    }
    let _ = timeout(
        Duration::from_secs(2),
        client.call(Method::Logout, Request::Logout(pb::LogoutRequest {})),
    )
    .await;
    println!("Signed out.");
    Ok(())
}
