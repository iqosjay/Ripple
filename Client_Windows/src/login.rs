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
use zeroize::Zeroizing;
mod vault;
pub(crate) use vault::Vault;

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

fn read_secret() -> io::Result<String> {
    if io::stdin().is_terminal() {
        rpassword::read_password()
    } else {
        read_line().map(|line| line.trim_end_matches(['\r', '\n']).to_owned())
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
        // Keep the TLS connection alive while the user types or checks the inbox.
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
        let deadline = if method == Method::RegistrationCode {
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

    async fn register(&mut self, email: &str) -> io::Result<Option<Zeroizing<String>>> {
        println!("\n  Create account   /   Verify your email");
        let password = loop {
            let first = Zeroizing::new(
                self.prompt("New password (15-128 characters): ", read_secret)
                    .await?,
            );
            if !valid_password(&first) {
                eprintln!("Use 15-128 characters, without control characters.");
                continue;
            }
            let second = Zeroizing::new(self.prompt("Confirm password: ", read_secret).await?);
            if first == second {
                break first;
            }
            eprintln!("Passwords do not match. No email sent.");
        };
        let request = pb::SendEmailCodeRequest {
            operation_id: operation(),
            email: email.to_owned(),
        };
        let challenge = match self
            .call(Method::RegistrationCode, Request::RegistrationCode(request))
            .await?
        {
            Response::RegistrationCode(reply) if reply.challenge_id.len() == 16 => reply,
            Response::Error(error) => return Err(rejected(&error)),
            _ => return Err(unexpected()),
        };
        println!("Check your inbox for the registration code.");
        for _ in 0..MAX_ATTEMPTS {
            let code = loop {
                let value = self.prompt("Verification code: ", read_secret).await?;
                if value.len() == 6 && value.bytes().all(|c| c.is_ascii_digit()) {
                    break value;
                }
                eprintln!("Enter exactly six digits.");
            };
            let input = pb::RegisterRequest {
                operation_id: operation(),
                challenge_id: challenge.challenge_id.clone(),
                email: email.to_owned(),
                code,
                password: password.as_bytes().to_vec(),
            };
            match self
                .call(Method::Register, Request::Register(input))
                .await?
            {
                Response::Register(_) => return Ok(Some(password)),
                Response::Error(error) if error.code() == pb::ErrorCode::InvalidCode => {
                    eprintln!("Invalid or expired registration code.")
                }
                Response::Error(error) if error.code() == pb::ErrorCode::Conflict => {
                    eprintln!("This account already exists. Sign in with its password.");
                    return Ok(None);
                }
                Response::Error(error) => return Err(rejected(&error)),
                _ => return Err(unexpected()),
            }
        }
        Err(io::Error::other("Verification attempts exhausted"))
    }

    async fn sign_in(&mut self, vault: &mut Vault) -> io::Result<Option<i32>> {
        loop {
            println!(
                "\n  Ripple   /   Email account\n  [Enter] Sign in    [R] Register    [Q] Quit"
            );
            let choice = self
                .prompt("> ", read_line)
                .await?
                .trim()
                .to_ascii_lowercase();
            let register = match choice.as_str() {
                "" | "l" | "login" => false,
                "r" | "register" => true,
                "q" | "quit" => return Ok(None),
                _ => continue,
            };
            let email = self
                .prompt("Email: ", read_line)
                .await?
                .trim()
                .to_ascii_lowercase();
            if !email.contains('@')
                || !email.bytes().all(|c| c.is_ascii_graphic())
                || email.len() > 254
            {
                eprintln!("Enter a valid email address.");
                continue;
            }
            let password = if register {
                let Some(password) = self.register(&email).await? else {
                    continue;
                };
                println!(
                    "\n  Registered   /   Sign in\n  Email      {email}\n  Password   ********"
                );
                let choice = self
                    .prompt("[Enter] Sign in    [B] Back > ", read_line)
                    .await?;
                if !choice.trim().is_empty() {
                    continue;
                }
                password
            } else {
                Zeroizing::new(self.prompt("Password: ", read_secret).await?)
            };
            let login = pb::PasswordLoginRequest {
                email: email.clone(),
                password: password.as_bytes().to_vec(),
            };
            drop(password);
            match self
                .call(Method::PasswordLogin, Request::PasswordLogin(login))
                .await?
            {
                Response::PasswordLogin(reply) => {
                    let session = reply.session.ok_or_else(unexpected)?;
                    let account = session.account.as_ref().ok_or_else(unexpected)?;
                    let uid = account_id(account)?;
                    if account.email != email {
                        return Err(unexpected());
                    }
                    vault.save(session, uid)?;
                    println!("Signed in.");
                    return Ok(Some(uid));
                }
                Response::Error(e) if e.code() == pb::ErrorCode::Unauthenticated => {
                    eprintln!("Incorrect email or password.")
                }
                Response::Error(e) => return Err(rejected(&e)),
                _ => return Err(unexpected()),
            }
        }
    }

    async fn recover(&mut self, vault: &mut Vault, refresh: bool) -> io::Result<Option<i32>> {
        let Some(saved) = vault.saved.as_ref() else {
            return Ok(None);
        };
        let uid = saved.user_id;
        if !refresh {
            let req = pb::ResumeSessionRequest {
                access_token: saved.access.clone(),
            };
            match self
                .call(Method::ResumeSession, Request::ResumeSession(req))
                .await?
            {
                Response::ResumeSession(reply) => {
                    if reply.session_id != saved.id
                        || account_id(reply.account.as_ref().ok_or_else(unexpected)?)? != uid
                    {
                        return Err(unexpected());
                    }
                    return Ok(Some(uid));
                }
                Response::Error(e) if revoked(&e) => {}
                Response::Error(e) => return Err(rejected(&e)),
                _ => return Err(unexpected()),
            }
        }
        let req = pb::RefreshSessionRequest {
            refresh_token: saved.refresh.clone(),
            operation_id: saved.operation.clone(),
        };
        match self
            .call(Method::RefreshSession, Request::RefreshSession(req))
            .await?
        {
            Response::RefreshSession(reply) => {
                let session = reply.session.ok_or_else(unexpected)?;
                if session.session_id != saved.id
                    || account_id(session.account.as_ref().ok_or_else(unexpected)?)? != uid
                {
                    return Err(unexpected());
                }
                vault.save(session, uid)?;
                Ok(Some(uid))
            }
            Response::Error(e) if revoked(&e) => {
                vault.clear()?;
                eprintln!("This session has expired. Please sign in again.");
                Ok(None)
            }
            Response::Error(e) => Err(rejected(&e)),
            _ => Err(unexpected()),
        }
    }

    async fn home(&mut self, vault: &mut Vault, uid: i32) -> io::Result<()> {
        println!("\n  Ripple   /   Account #{uid}\n  [P] Profile   [C] Contacts   [G] Groups   [Q] Close   [L] Sign out");
        let mut initial = true;
        loop {
            let line = if initial {
                initial = false;
                String::from("p")
            } else {
                match self.prompt("Ripple > ", read_line).await {
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                    result => result?,
                }
            };
            let (method, payload) = match line.trim().to_ascii_lowercase().as_str() {
                "q" | "quit" | "/quit" => {
                    println!("Closed. Session saved.");
                    return Ok(());
                }
                "l" | "logout" | "/logout" => {
                    (Method::Logout, Request::Logout(pb::LogoutRequest {}))
                }
                "p" | "/profile" => (
                    Method::GetProfile,
                    Request::GetProfile(pb::GetProfileRequest {}),
                ),
                "c" | "/contacts" => (
                    Method::ListContacts,
                    Request::ListContacts(Default::default()),
                ),
                "g" | "/groups" => (Method::ListGroups, Request::ListGroups(Default::default())),
                _ => {
                    println!("Use P, C, G, Q or L.");
                    continue;
                }
            };
            let mut response = self.call(method, payload.clone()).await?;
            if matches!(&response,Response::Error(e) if e.code()==pb::ErrorCode::Unauthenticated && !e.retryable)
            {
                if self.recover(vault, true).await?.is_none() {
                    return Ok(());
                }
                response = self.call(method, payload).await?;
            }
            match response {
                Response::GetProfile(profile) => {
                    let account = profile.account.ok_or_else(unexpected)?;
                    if account_id(&account)? != uid {
                        return Err(unexpected());
                    }
                    println!(
                        "  {}  |  {}",
                        clean(&account.profile.ok_or_else(unexpected)?.nickname),
                        clean(&account.email)
                    );
                }
                Response::ListGroups(reply) => {
                    println!("  Groups ({})", reply.groups.len());
                    for g in reply.groups {
                        println!("  #{}  {}", g.group_id, clean(&g.name));
                    }
                }
                Response::ListContacts(reply) => {
                    println!("  Contacts and requests ({})", reply.contacts.len());
                    for c in reply.contacts {
                        let state = c.state();
                        if let Some(user) = c.peer {
                            println!(
                                "  #{}  {}  [{state:?}]",
                                user.user_id,
                                clean(&user.nickname)
                            );
                        }
                    }
                }
                Response::Logout(_) => {
                    vault.clear()?;
                    println!("Signed out.");
                    return Ok(());
                }
                Response::Error(e) => return Err(rejected(&e)),
                _ => return Err(unexpected()),
            }
        }
    }
}

fn operation() -> Vec<u8> {
    Uuid::new_v4().as_bytes().to_vec()
}

fn clean(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}

fn valid_password(password: &str) -> bool {
    (15..=128).contains(&password.chars().count())
        && !password.trim().is_empty()
        && !password.chars().any(char::is_control)
}

fn account_id(account: &pb::Account) -> io::Result<i32> {
    account
        .profile
        .as_ref()
        .map(|p| p.user_id)
        .filter(|&uid| uid >= 10_000)
        .ok_or_else(unexpected)
}
fn revoked(error: &pb::Error) -> bool {
    !error.retryable
        && matches!(
            error.code(),
            pb::ErrorCode::Unauthenticated | pb::ErrorCode::SessionReplaced
        )
}

pub(crate) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    heartbeat_ms: u32,
    vault: &mut Vault,
) -> io::Result<()> {
    let mut client = Client {
        stream,
        heartbeat: Duration::from_millis(heartbeat_ms.into()),
        next_id: 3,
    };
    let uid = if let Some(uid) = client.recover(vault, false).await? {
        println!("Session restored.");
        uid
    } else {
        let Some(uid) = client.sign_in(vault).await? else {
            return Ok(());
        };
        uid
    };
    client.home(vault, uid).await
}
