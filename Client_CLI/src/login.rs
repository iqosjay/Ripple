use std::{
    io::{self, IsTerminal, Write},
    time::Duration,
};

use crate::connection_error;
use crate::strings as t;
use ripple_client_core::{
    operation,
    rl::{self, request::Payload as Request, response::Payload as Response},
    valid_password, AsyncClient, Status,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::oneshot,
    time::timeout,
};
#[cfg(test)]
use uuid::Uuid;
use zeroize::Zeroizing;
mod center;
mod direct;
mod drafts;
mod home;
mod terminal;
mod vault;
#[cfg(target_os = "linux")]
pub use vault::DesktopVault;
pub(crate) use vault::Vault;

#[cfg(test)]
mod tests;

const MAX_ATTEMPTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verification {
    Register,
    Reset,
}

impl Verification {
    fn instructions(self) -> &'static str {
        match self {
            Self::Register => t::signup_sent(),
            Self::Reset => t::reset_sent(),
        }
    }
}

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

fn read_password() -> io::Result<String> {
    // Only interactive passwords get feedback. Keep OTPs and piped input silent.
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return read_secret();
    }
    let config = rpassword::ConfigBuilder::new()
        .password_feedback_mask('*')
        .build();
    rpassword::read_password_with_config(config)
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
    #[cfg(windows)]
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
                    eprintln!("{}", t::lost_enter());
                    let _ = input.await;
                }
                return Err(error);
            }
        }
    }

    async fn new_password(&mut self) -> io::Result<Option<Zeroizing<String>>> {
        loop {
            let first = Zeroizing::new(self.prompt(t::password_new(), read_password).await?);
            if first.is_empty() {
                return Ok(None);
            }
            if !valid_password(&first) {
                eprintln!("{}", t::password_rules());
                continue;
            }
            let second = Zeroizing::new(self.prompt(t::confirm_password(), read_password).await?);
            if first == second {
                return Ok(Some(first));
            }
            eprintln!("{}", t::different_password());
        }
    }

    async fn verify_password(
        &mut self,
        purpose: Verification,
        email: &str,
        password: &str,
    ) -> io::Result<bool> {
        let op = operation();
        let issued = match purpose {
            Verification::Register => self.core.request_code(email, &op).await,
            Verification::Reset => self.core.request_reset_code(email, &op).await,
        };
        let challenge = match issued {
            Ok(challenge) => challenge.challenge_id,
            Err(Status::RateLimited) => {
                eprintln!("{}", t::wait());
                return Ok(false);
            }
            Err(status) => return Err(self.error(status)),
        };
        println!("{}", purpose.instructions());
        for _ in 0..MAX_ATTEMPTS {
            let code = loop {
                let value = Zeroizing::new(self.prompt(t::code(), read_secret).await?);
                if value.is_empty() {
                    return Ok(false);
                }
                if value.len() == 6 && value.bytes().all(|c| c.is_ascii_digit()) {
                    break value;
                }
                eprintln!("{}", t::code_digits());
            };
            let op = operation();
            let result = match purpose {
                Verification::Register => {
                    self.core
                        .register(email, &code, &challenge, &op, password.as_bytes())
                        .await
                }
                Verification::Reset => {
                    self.core
                        .reset_password(email, &code, &challenge, &op, password.as_bytes())
                        .await
                }
            };
            match result {
                Ok(()) => return Ok(true),
                Err(Status::InvalidCode) => match purpose {
                    Verification::Register => eprintln!("{}", t::bad_registration()),
                    Verification::Reset => eprintln!("{}", t::bad_reset()),
                },
                Err(_)
                    if purpose == Verification::Register
                        && self.core.error_code() == Some(rl::ErrorCode::Conflict) =>
                {
                    eprintln!("{}", t::exists());
                    return Ok(false);
                }
                Err(status) => return Err(self.error(status)),
            }
        }
        eprintln!("{}", t::exhausted());
        Ok(false)
    }

    async fn sign_in(&mut self, vault: &mut Vault) -> io::Result<Option<i32>> {
        loop {
            println!(
                "\n  Ripple   /   {}\n  {}",
                t::email_account(),
                t::login_choices()
            );
            let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
            if interactive {
                println!("  [S] 🌐 {}", t::language());
            }
            let choice = self
                .prompt("> ", read_line)
                .await?
                .trim()
                .to_ascii_lowercase();
            let purpose = match choice.as_str() {
                "" | "l" | "login" => None,
                "r" | "register" => Some(Verification::Register),
                "f" | "reset" => Some(Verification::Reset),
                "q" | "quit" => return Ok(None),
                "s" if interactive => {
                    use crate::language;
                    for i in 0..language::TAGS.len() {
                        let mark = if i == language::selected() {
                            "✓"
                        } else {
                            " "
                        };
                        println!("  {mark} [{i}] {}", language::name(i));
                    }
                    let value = self.prompt("> ", read_line).await?;
                    if let Ok(index) = value.trim().parse::<usize>() {
                        if index < language::TAGS.len() && language::select(index).is_err() {
                            eprintln!("{}", t::save_language_failed());
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let email = self
                .prompt(t::email_prompt(), read_line)
                .await?
                .trim()
                .to_ascii_lowercase();
            if !ripple_client_core::valid_email(&email) {
                eprintln!("{}", t::email_error());
                continue;
            }
            let mut prefilled = None;
            if let Some(purpose) = purpose {
                let title = match purpose {
                    Verification::Register => t::register(),
                    Verification::Reset => t::reset(),
                };
                println!("\n  {title}   /   {}", t::verify_email());
                println!("{}", t::blank_back());
                if purpose == Verification::Reset {
                    println!("{}", t::reset_logout());
                }
                let Some(password) = self.new_password().await? else {
                    continue;
                };
                if !self.verify_password(purpose, &email, &password).await? {
                    continue;
                }
                match purpose {
                    Verification::Register => {
                        println!(
                            "\n  {}\n  {}      {email}\n  {}   ********",
                            t::registered(),
                            t::email(),
                            t::password()
                        );
                        let choice = self.prompt(t::login_back(), read_line).await?;
                        if !choice.trim().is_empty() {
                            continue;
                        }
                        prefilled = Some(password);
                    }
                    Verification::Reset => {
                        println!("\n  {}", t::reset_ok());
                        println!("  {}      {email}\n  {}", t::email(), t::back_blank());
                    }
                }
            }
            let password = match prefilled {
                Some(value) => value,
                None => Zeroizing::new(self.prompt(t::password_prompt(), read_password).await?),
            };
            if password.is_empty() {
                continue;
            }
            match self.core.login(&email, password.as_bytes()).await {
                Ok(()) => {
                    self.save(vault)?;
                    println!("{}", t::signed_in());
                    return Ok(Some(self.core.user_id()));
                }
                Err(Status::Rejected) | Err(Status::Invalid) => {
                    eprintln!("{}", t::wrong_password())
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
            self.core.device_secret(),
        )
    }

    async fn recover(&mut self, vault: &mut Vault, refresh: bool) -> io::Result<Option<i32>> {
        let Some(saved) = vault.saved.as_ref() else {
            return Ok(None);
        };
        let uid = saved.user_id;
        if !refresh {
            self.core
                .set_device_secret(&saved.device_secret)
                .map_err(connection_error)?;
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
        self.core
            .set_device_secret(&saved.device_secret)
            .map_err(connection_error)?;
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
                eprintln!("{}", t::expired());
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
                return Err(io::Error::other(t::revoked()));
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
            Response::Error(e) if e.retryable => return Err(io::Error::other(t::retry_profile())),
            Response::Error(_) => {}
            _ => return Err(unexpected()),
        }
        vault.set_profile(uid, None)?;
        Ok(response)
    }

    async fn home(&mut self, vault: &mut Vault, uid: i32) -> io::Result<()> {
        self.core
            .configure_delivery(vault.delivery_directory())
            .map_err(connection_error)?;
        if vault.pending_profile(uid)?.is_some() {
            if let Response::Error(e) = self.send_profile(vault, uid).await? {
                eprintln!("{}: {}", t::rejected_profile(), e.code().as_str_name());
            }
        }
        let mut home = home::Home::new(uid);
        self.watching = io::stdin().is_terminal() && io::stdout().is_terminal();
        if self.watching {
            home.load(self, vault, home::Tab::Contacts).await?;
        }
        self.core.poll_current().await.map_err(connection_error)?;
        home.load(self, vault, home::Tab::Me).await?;
        if self.watching {
            terminal::run(self, vault, &mut home).await?;
            if vault.saved.is_some() {
                println!("{}", t::closed());
            } else {
                println!("{}", t::signed_out());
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
        println!("{}", t::restored());
        uid
    } else {
        let Some(uid) = client.sign_in(vault).await? else {
            return Ok(());
        };
        uid
    };
    client.home(vault, uid).await
}
