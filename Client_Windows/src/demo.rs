use std::{
    collections::HashMap,
    io::{self, BufRead, IsTerminal, Write},
    time::Duration,
};

use ripple_wire::{
    demo::{User, CHAT_ID, MAX_TEXT_BYTES, USERS},
    message_text,
    pb::{self, frame::Packet, request::Payload as Request, response::Payload as Response, Method},
    read_frame, write_frame, VERSION,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc,
    time::{interval_at, timeout, Instant, MissedTickBehavior},
};
use uuid::Uuid;

mod media;
#[cfg(test)]
mod tests;

const RESYNC_INTERVAL: Duration = Duration::from_secs(20);

fn new_id() -> Vec<u8> {
    Uuid::new_v4().as_bytes().to_vec()
}

fn unexpected() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unexpected demo response")
}

fn render_text(sender: &str, text: &str) -> io::Result<String> {
    if !message_text::valid(text, MAX_TEXT_BYTES) {
        return Err(unexpected());
    }
    let mut output = format!("{sender}: ");
    for ch in text.chars() {
        match ch {
            // Keep the actual sender visible even if a line imitates a command or another user.
            '\n' => {
                output.push('\n');
                output.push_str(sender);
                output.push_str(" | ");
            }
            // Escape Unicode separators and direction overrides only in the terminal rendering.
            '\u{061c}'
            | '\u{200e}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{206f}' => {
                output.extend(ch.escape_unicode());
            }
            _ => output.push(ch),
        }
    }
    Ok(output)
}

struct Client<W> {
    writer: W,
    incoming: mpsc::Receiver<io::Result<pb::Frame>>,
    next_id: u64,
    cursor: i64,
    latest: i64,
    authenticated: bool,
    attachments: HashMap<i64, pb::FileInfo>,
}

// Keep exactly one frame reader across stdin, timer and RPC transitions. Only a permanent
// shutdown may cancel a read that has already consumed part of a length prefix or body.
async fn receive<R: AsyncRead + Unpin>(mut reader: R, tx: mpsc::Sender<io::Result<pb::Frame>>) {
    loop {
        let frame = tokio::select! {
            _ = tx.closed() => return,
            result = read_frame(&mut reader) => match result {
                Ok(Some(frame)) => Ok(frame),
                Ok(None) => return,
                Err(error) => Err(error),
            },
        };
        let failed = frame.is_err();
        if tx.send(frame).await.is_err() || failed {
            return;
        }
    }
}

impl<W: AsyncWrite + Unpin> Client<W> {
    async fn next_frame(&mut self) -> io::Result<pb::Frame> {
        let frame = self
            .incoming
            .recv()
            .await
            .ok_or(io::ErrorKind::UnexpectedEof)??;
        if frame.version != VERSION {
            return Err(unexpected());
        }
        Ok(frame)
    }

    fn push(&mut self, frame: pb::Frame) -> io::Result<()> {
        let Some(Packet::Event(pb::Event {
            payload: Some(pb::event::Payload::Sync(event)),
        })) = frame.packet
        else {
            return Err(unexpected());
        };
        if !self.authenticated {
            return Err(unexpected());
        }
        self.latest = self.latest.max(event.sync_seq);
        if event.sync_seq > self.cursor + 1 {
            // History may still be in flight. Pull the gap from the last contiguous event.
            return Ok(());
        }
        self.display(event)
    }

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
            write_frame(&mut self.writer, &frame).await?;
            loop {
                let reply = self.next_frame().await?;
                if matches!(reply.packet, Some(Packet::Event(_))) {
                    self.push(reply)?;
                    continue;
                }
                if reply.request_id != request_id || reply.method != method as i32 {
                    return Err(unexpected());
                }
                break reply.packet.ok_or_else(unexpected);
            }
        })
        .await??;
        let Packet::Response(response) = reply else {
            return Err(unexpected());
        };
        match response.payload.ok_or_else(unexpected)? {
            Response::Error(error)
                if method == Method::DownloadChunk
                    && matches!(
                        error.code(),
                        pb::ErrorCode::NotFound
                            | pb::ErrorCode::PermissionDenied
                            | pb::ErrorCode::Unavailable
                    ) =>
            {
                Ok(Response::Error(error))
            }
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
                    self.authenticated = true;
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

    fn display(&mut self, event: pb::SyncEvent) -> io::Result<()> {
        if event.sync_seq <= 0 {
            return Err(unexpected());
        }
        if event.sync_seq <= self.cursor {
            return Ok(());
        }
        let Some(pb::sync_event::Update::Message(message)) = event.update else {
            return Err(unexpected());
        };
        if event.sync_seq != self.cursor + 1
            || message.key.is_none_or(|key| {
                key.conversation_id != CHAT_ID || key.message_id != event.sync_seq
            })
        {
            return Err(unexpected());
        }
        let user = USERS
            .iter()
            .find(|u| u.id == message.sender_id)
            .ok_or_else(unexpected)?;
        match message
            .body
            .and_then(|body| body.content)
            .ok_or_else(unexpected)?
        {
            pb::message_body::Content::Text(content) => {
                println!("{}", render_text(user.name, &content.text)?);
            }
            content => {
                let (file, label) = media::describe(content)?;
                println!("{}: [#{} {}]", user.name, event.sync_seq, label);
                self.attachments.insert(event.sync_seq, file);
            }
        }
        self.cursor = event.sync_seq;
        Ok(())
    }

    async fn synchronize(&mut self) -> io::Result<()> {
        loop {
            let after_seq = self.cursor;
            let request = pb::GetUpdatesRequest {
                after_seq,
                limit: 64,
            };
            let Response::GetUpdates(page) = self
                .call(Method::GetUpdates, Request::GetUpdates(request))
                .await?
            else {
                return Err(unexpected());
            };
            self.latest = self.latest.max(page.through_seq);
            for event in page.events {
                self.display(event)?;
            }
            if !page.has_more && self.cursor >= self.latest {
                return Ok(());
            }
            if self.cursor == after_seq {
                return Err(unexpected());
            }
        }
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
    let (reader, writer) = tokio::io::split(stream);
    let (tx, incoming) = mpsc::channel(4);
    // Hello and Ping already consumed IDs 1 and 2.
    let client = Client {
        writer,
        incoming,
        next_id: 3,
        cursor: 0,
        latest: 0,
        authenticated: false,
        attachments: HashMap::new(),
    };
    let (_, result) = tokio::join!(receive(reader, tx), chat(client, index));
    result
}

async fn chat<W: AsyncWrite + Unpin>(mut client: Client<W>, index: usize) -> io::Result<()> {
    client.sign_in(USERS[index]).await?;
    println!(
        "Chat with {}. Enter a message or /quit. Demo messages disappear on server restart.",
        USERS[1 - index].name
    );
    println!("Save an image, audio or round video with /save <message-id> <new-file-path>.");

    // A detached reader lets the network loop exit on Ctrl+C or a lost session, even mid-line.
    let (tx, mut rx) = mpsc::channel(8);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    client.synchronize().await?;
    let mut timer = interval_at(Instant::now() + RESYNC_INTERVAL, RESYNC_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            frame = client.next_frame() => client.push(frame?)?,
            _ = timer.tick() => client.synchronize().await?,
            input = rx.recv() => {
                let Some(line) = input else { break };
                let text = line?;
                if text.trim() == "/quit" {
                    break;
                }
                if let Some(args) = text.strip_prefix("/save ") {
                    client.save(args.trim()).await?;
                } else if message_text::valid(&text, MAX_TEXT_BYTES) {
                    client.send(text).await?;
                } else if !text.trim().is_empty() {
                    eprintln!("Use a single text line of at most {MAX_TEXT_BYTES} UTF-8 bytes.");
                }
            }
        }
        if client.latest > client.cursor {
            client.synchronize().await?;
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
