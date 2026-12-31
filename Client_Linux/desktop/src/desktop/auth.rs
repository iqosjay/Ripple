use super::*;
use ripple_client_core::{normalized_email, valid_password};
use std::{io, net::SocketAddr};

pub(super) struct Endpoint {
    pub address: SocketAddr,
    pub ca: Vec<u8>,
}

impl Endpoint {
    pub fn load() -> io::Result<Self> {
        #[cfg(debug_assertions)]
        if std::env::var_os("RIPPLE_TEST_PORT").is_some()
            || std::env::var_os("RIPPLE_TEST_CA").is_some()
        {
            let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
            let port = std::env::var("RIPPLE_TEST_PORT")
                .ok()
                .and_then(|p| p.parse::<u16>().ok())
                .filter(|p| *p != 0)
                .ok_or_else(invalid)?;
            let path = std::env::var_os("RIPPLE_TEST_CA").ok_or_else(invalid)?;
            return Ok(Self {
                address: ([127, 0, 0, 1], port).into(),
                ca: std::fs::read(path)?,
            });
        }
        Ok(Self {
            address: ([139, 155, 144, 91], 7444).into(),
            ca: include_bytes!("../../../../Client_Android/app/src/main/res/raw/email_ca.crt")
                .to_vec(),
        })
    }

    pub fn connect(&self, vault: &mut DesktopVault) -> Result<Client> {
        let open = |device: &[u8]| {
            Client::open(
                &self.address.ip().to_string(),
                self.address.port(),
                &self.ca,
                device,
                rl::Platform::LinuxDesktop,
            )
            // A failed Hello is not evidence that a saved login was revoked.
            .map_err(|status| match status {
                Status::Invalid | Status::Rejected => Status::Unsupported,
                other => other,
            })
        };
        let mut c = open(vault.device())?;
        vault.resume(&mut c, open)?;
        if c.user_id() > 0 {
            c.configure_delivery(vault.delivery_directory())?;
        }
        Ok(c)
    }
}

pub(super) struct Challenge {
    email: String,
    purpose: String,
    id: Vec<u8>,
}

pub(super) fn handle(
    c: &mut Client,
    cmd: &Request,
    vault: &mut DesktopVault,
    pending: &mut Option<Challenge>,
) -> Result<Value> {
    let email = normalized_email(cmd.string("email")?).ok_or(Status::Invalid)?;
    if cmd.op() == "code" {
        let purpose = cmd.string("purpose")?;
        let code = match purpose {
            "register" => c.request_code(&email, &operation())?,
            "reset" => c.request_reset_code(&email, &operation())?,
            _ => return Err(Status::Invalid),
        };
        *pending = Some(Challenge {
            email,
            purpose: purpose.to_string(),
            id: code.challenge_id,
        });
        return Ok(json!({"retry": code.resend_after_ms.div_ceil(1000)}));
    }
    let password = cmd.string("password")?;
    if !valid_password(password) {
        return Err(Status::Invalid);
    }
    match cmd.op() {
        "login" => {
            c.login(&email, password.as_bytes())?;
            if vault.remember(c).is_err() {
                let _ = c.logout();
                return Err(Status::Unavailable);
            }
            c.configure_delivery(vault.delivery_directory())?;
        }
        "register" | "reset" => {
            let challenge = pending
                .as_ref()
                .filter(|ch| ch.email == email && ch.purpose == cmd.op())
                .ok_or(Status::InvalidCode)?;
            let code = cmd.string("code")?;
            if cmd.op() == "reset" {
                c.reset_password(
                    &email,
                    code,
                    &challenge.id,
                    &operation(),
                    password.as_bytes(),
                )?;
            } else {
                c.register(
                    &email,
                    code,
                    &challenge.id,
                    &operation(),
                    password.as_bytes(),
                )?;
            }
        }
        _ => return Err(Status::Invalid),
    }
    *pending = None;
    Ok(json!({}))
}
