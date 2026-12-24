use std::{
    io::{self, IsTerminal, Write},
    time::Duration,
};

use ripple_wire::{
    pb::{self, frame::Packet, request::Payload as Request, response::Payload as Response, Method},
    write_frame, VERSION,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::oneshot,
    time::timeout,
};
use uuid::Uuid;

use crate::probe;

#[cfg(test)]
mod tests;

const RPC_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ATTEMPTS: usize = 5;

fn unexpected() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unexpected email login response",
    )
}

fn rejected(error: &pb::Error) -> io::Error {
    io::Error::other(error.code().as_str_name())
}

fn read_line() -> io::Result<String> {
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(line)
}

fn read_code() -> io::Result<String> {
    if io::stdin().is_terminal() {
        rpassword::read_password()
    } else {
        read_line()
    }
}

struct Client<'a, S> {
    stream: &'a mut S,
    heartbeat: Duration,
    next_id: u64,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Client<'_, S> {
    async fn prompt(
        &mut self,
        label: &str,
        read: fn() -> io::Result<String>,
    ) -> io::Result<String> {
        print!("{label}");
        io::stdout().flush()?;
        let (tx, mut input) = oneshot::channel();
        std::thread::Builder::new().spawn(move || {
            let _ = tx.send(read());
        })?;
        // The challenge belongs to this connection. Keep it alive while the email arrives.
        loop {
            if let Ok(result) = timeout(self.heartbeat, &mut input).await {
                return result.map_err(io::Error::other)?;
            }
            let id = self.next_id;
            self.next_id += 1;
            let ping = timeout(RPC_TIMEOUT, probe::ping(self.stream, id))
                .await
                .map_err(io::Error::from)
                .and_then(|result| result);
            if let Err(error) = ping {
                // Let rpassword restore the terminal before exiting. A pipe can be abandoned.
                if io::stdin().is_terminal() {
                    eprintln!("Connection lost. Press Enter to exit.");
                    let _ = input.await;
                }
                return Err(error);
            }
        }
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
        let deadline = if method == Method::SendEmailCode {
            Duration::from_secs(45)
        } else {
            RPC_TIMEOUT
        };
        let packet = timeout(deadline, async {
            write_frame(self.stream, &frame).await?;
            probe::expect_reply(self.stream, request_id, method).await
        })
        .await??;
        let Packet::Response(reply) = packet else {
            return Err(unexpected());
        };
        reply.payload.ok_or_else(unexpected)
    }

    async fn sign_in(
        &mut self,
        email: &str,
        read: fn() -> io::Result<String>,
    ) -> io::Result<pb::LoginResponse> {
        let request = pb::SendEmailCodeRequest {
            operation_id: Uuid::new_v4().into_bytes().to_vec(),
            email: email.to_owned(),
        };
        let challenge = match self
            .call(Method::SendEmailCode, Request::SendEmailCode(request))
            .await?
        {
            Response::SendEmailCode(reply) if reply.challenge_id.len() == 16 => reply,
            Response::Error(error) => return Err(rejected(&error)),
            _ => return Err(unexpected()),
        };
        println!("Check your email for a six-digit code.");
        for _ in 0..MAX_ATTEMPTS {
            let code = loop {
                let line = self.prompt("Verification code: ", read).await?;
                let code = line.trim();
                if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
                    break code.to_owned();
                }
                eprintln!("Enter exactly six digits.");
            };
            let request = pb::LoginRequest {
                operation_id: Uuid::new_v4().into_bytes().to_vec(),
                challenge_id: challenge.challenge_id.clone(),
                code,
            };
            match self.call(Method::Login, Request::Login(request)).await? {
                Response::Login(login) => return Ok(login),
                Response::Error(error) if error.code() == pb::ErrorCode::InvalidCode => {
                    eprintln!("Invalid or expired code.");
                }
                Response::Error(error) => return Err(rejected(&error)),
                _ => return Err(unexpected()),
            }
        }
        Err(io::Error::other("verification attempts exhausted"))
    }

    async fn verify_and_logout(&mut self, email: &str, login: pb::LoginResponse) -> io::Result<()> {
        let profile = self
            .call(
                Method::GetProfile,
                Request::GetProfile(pb::GetProfileRequest {}),
            )
            .await?;
        // A complete application-level error still leaves the connection usable for Logout.
        let verified = verify_profile(email, login, profile);
        match self
            .call(Method::Logout, Request::Logout(pb::LogoutRequest {}))
            .await?
        {
            Response::Logout(_) => println!("Signed out."),
            Response::Error(error) => return Err(rejected(&error)),
            _ => return Err(unexpected()),
        }
        verified
    }
}

fn verify_profile(email: &str, login: pb::LoginResponse, profile: Response) -> io::Result<()> {
    let account = login
        .session
        .and_then(|s| s.account)
        .ok_or_else(unexpected)?;
    let user_id = account.profile.ok_or_else(unexpected)?.user_id;
    if user_id < 10_000 || !account.email.eq_ignore_ascii_case(email) {
        return Err(unexpected());
    }
    println!(
        "Logged in. User ID: {user_id} | Registered: {}",
        login.registered
    );
    let current = match profile {
        Response::GetProfile(reply) => reply.account.ok_or_else(unexpected)?,
        Response::Error(error) => return Err(rejected(&error)),
        _ => return Err(unexpected()),
    };
    if current.email != account.email || current.profile.ok_or_else(unexpected)?.user_id != user_id
    {
        return Err(unexpected());
    }
    println!("Profile verified.");
    Ok(())
}

pub(crate) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    heartbeat_ms: u32,
) -> io::Result<()> {
    let mut client = Client {
        stream,
        heartbeat: Duration::from_millis(heartbeat_ms.into()),
        next_id: 3, // Hello and Ping used IDs 1 and 2.
    };
    let line = client.prompt("Email: ", read_line).await?;
    let email = line.trim();
    if email.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "email required",
        ));
    }
    let login = client.sign_in(email, read_code).await?;
    client.verify_and_logout(email, login).await
}
