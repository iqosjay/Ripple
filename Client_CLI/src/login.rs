use std::{
    io::{self, IsTerminal, Write},
    time::Duration,
};

use crate::connection_error;
use ripple_client_core::{
    operation,
    rl::{self, request::Payload as Request, response::Payload as Response},
    AsyncClient, Status,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::oneshot,
    time::timeout,
};
#[cfg(test)]
use uuid::Uuid;
use zeroize::Zeroizing;
mod direct;
mod drafts;
mod home;
mod terminal;
mod vault;
pub(crate) use vault::Vault;

#[cfg(test)]
mod tests;

const MAX_ATTEMPTS: usize = 5;

fn unexpected() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unexpected email login response",
    )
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
    core: &'a mut AsyncClient<S>,
    inbox_dirty: bool,
    profile_dirty: bool,
    access_changed: bool,
    watching: bool,
    heartbeat: Duration,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Client<'_, S> {
    fn new(core: &mut AsyncClient<S>) -> Client<'_, S> {
        let heartbeat = Duration::from_millis(core.hello().heartbeat_interval_ms.into());
        Client {
            core,
            inbox_dirty: false,
            profile_dirty: false,
            access_changed: false,
            watching: false,
            heartbeat,
        }
    }

    fn error(&self, status: Status) -> io::Error {
        match self.core.error_code() {
            Some(code) => io::Error::other(code.as_str_name()),
            None => connection_error(status),
        }
    }

    fn collect_changes(&mut self) {
        self.inbox_dirty |= self.core.take_inbox_change();
        self.inbox_dirty |= self.core.take_group_change();
        let profiles = self.core.take_profile_changes();
        self.inbox_dirty |= !profiles.is_empty();
        self.profile_dirty |= !profiles.is_empty();
        self.access_changed |= profiles.access_changed;
    }

    async fn receive_event(&mut self) -> io::Result<()> {
        self.core.receive_event().await.map_err(connection_error)?;
        self.collect_changes();
        Ok(())
    }

    async fn ping(&mut self) -> io::Result<()> {
        self.core.ping().await.map_err(connection_error)?;
        self.collect_changes();
        Ok(())
    }

    // Native Windows dialogs may stay open longer than a heartbeat interval.
    async fn dialog<T: Send + 'static>(
        &mut self,
        show: impl FnOnce() -> T + Send + 'static,
    ) -> io::Result<T> {
        let mut dialog = tokio::task::spawn_blocking(show);
        loop {
            if let Ok(result) = timeout(self.heartbeat, &mut dialog).await {
                return Ok(result?);
            }
            self.ping().await?;
        }
    }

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
            if let Err(error) = self.ping().await {
                // Let rpassword restore the terminal before exiting. A pipe can be abandoned.
                if io::stdin().is_terminal() {
                    eprintln!("Connection lost. Press Enter to exit.");
                    let _ = input.await;
                }
                return Err(error);
            }
        }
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
        let challenge = self
            .core
            .request_code(email, &operation())
            .await
            .map_err(|status| self.error(status))?;
        println!("Check your inbox for the registration code.");
        for _ in 0..MAX_ATTEMPTS {
            let code = loop {
                let value = self.prompt("Verification code: ", read_secret).await?;
                if value.len() == 6 && value.bytes().all(|c| c.is_ascii_digit()) {
                    break value;
                }
                eprintln!("Enter exactly six digits.");
            };
            let code = Zeroizing::new(code);
            match self
                .core
                .register(
                    email,
                    &code,
                    &challenge.challenge_id,
                    &operation(),
                    password.as_bytes(),
                )
                .await
            {
                Ok(()) => return Ok(Some(password)),
                Err(Status::InvalidCode) => eprintln!("Invalid or expired registration code."),
                Err(_) if self.core.error_code() == Some(rl::ErrorCode::Conflict) => {
                    eprintln!("This account already exists. Sign in with its password.");
                    return Ok(None);
                }
                Err(status) => return Err(self.error(status)),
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
            if !ripple_client_core::valid_email(&email) {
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
            match self.core.login(&email, password.as_bytes()).await {
                Ok(()) => {
                    self.save(vault)?;
                    println!("Signed in.");
                    return Ok(Some(self.core.user_id()));
                }
                Err(Status::Rejected) | Err(Status::Invalid) => {
                    eprintln!("Incorrect email or password.")
                }
                Err(status) => return Err(self.error(status)),
            }
        }
    }

    fn save(&self, vault: &mut Vault) -> io::Result<()> {
        vault.save(
            self.core.user_id(),
            self.core.session_id(),
            self.core.token(false),
            self.core.token(true),
        )
    }

    async fn recover(&mut self, vault: &mut Vault, refresh: bool) -> io::Result<Option<i32>> {
        let Some(saved) = vault.saved.as_ref() else {
            return Ok(None);
        };
        let uid = saved.user_id;
        if !refresh {
            match self.core.resume(&saved.access).await {
                Ok(()) => {
                    if self.core.session_id() != saved.id || self.core.user_id() != uid {
                        return Err(unexpected());
                    }
                    return Ok(Some(uid));
                }
                Err(Status::Rejected) => {}
                Err(status) => return Err(self.error(status)),
            }
        }
        match self.core.refresh(&saved.refresh, &saved.operation).await {
            Ok(()) => {
                if self.core.session_id() != saved.id || self.core.user_id() != uid {
                    return Err(unexpected());
                }
                self.save(vault)?;
                Ok(Some(uid))
            }
            Err(Status::Rejected) => {
                vault.clear()?;
                eprintln!("This session has expired. Please sign in again.");
                Ok(None)
            }
            Err(status) => Err(self.error(status)),
        }
    }

    async fn authorized(&mut self, vault: &mut Vault, payload: Request) -> io::Result<Response> {
        let mut response = self
            .core
            .request(payload.clone())
            .await
            .map_err(connection_error)?;
        if matches!(&response, Response::Error(e) if revoked(e)) {
            let expected = self.core.user_id();
            if self.recover(vault, true).await? != Some(expected) {
                return Err(io::Error::other("Session revoked. Please sign in again."));
            }
            // Retry the exact operation, including its idempotency key.
            response = self.core.request(payload).await.map_err(connection_error)?;
        }
        self.collect_changes();
        Ok(response)
    }

    async fn send_profile(&mut self, vault: &mut Vault, uid: i32) -> io::Result<Response> {
        if self.core.user_id() != uid {
            return Err(unexpected());
        }
        let patch = vault.pending_profile(uid)?.ok_or_else(unexpected)?;
        let response = self
            .authorized(vault, Request::UpdateProfile(patch))
            .await?;
        if self.core.user_id() != uid {
            return Err(unexpected());
        }
        match &response {
            Response::UpdateProfile(v) if v.profile.as_ref().is_some_and(|p| p.user_id == uid) => {}
            Response::Error(e) if e.retryable => {
                return Err(io::Error::other(
                    "Profile edit saved for retry on next sign-in.",
                ))
            }
            Response::Error(_) => {}
            _ => return Err(unexpected()),
        }
        vault.set_profile(uid, None)?;
        Ok(response)
    }

    async fn home(&mut self, vault: &mut Vault, uid: i32) -> io::Result<()> {
        if vault.pending_profile(uid)?.is_some() {
            if let Response::Error(e) = self.send_profile(vault, uid).await? {
                eprintln!("Profile edit rejected: {}", e.code().as_str_name());
            }
        }
        let mut home = home::Home::new(uid);
        home.load(self, vault, home::Tab::Me).await?;
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            self.watching = true;
            terminal::run(self, vault, &mut home).await?;
            if vault.saved.is_some() {
                println!("Closed. Session saved.");
            } else {
                println!("Signed out.");
            }
            Ok(())
        } else {
            home.lines(self, vault).await
        }
    }
}

fn clean(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}

fn valid_password(password: &str) -> bool {
    (15..=128).contains(&password.chars().count())
        && !password.trim().is_empty()
        && !password.chars().any(char::is_control)
}

fn account_id(account: &rl::Account) -> io::Result<i32> {
    account
        .profile
        .as_ref()
        .map(|p| p.user_id)
        .filter(|&uid| uid >= 10_000)
        .ok_or_else(unexpected)
}
fn revoked(error: &rl::Error) -> bool {
    !error.retryable
        && matches!(
            error.code(),
            rl::ErrorCode::Unauthenticated | rl::ErrorCode::SessionReplaced
        )
}

pub(crate) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    core: &mut AsyncClient<S>,
    vault: &mut Vault,
) -> io::Result<()> {
    let mut client = Client::new(core);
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
