//! Only the two isolated demo identities share a public test code.

#[cfg(target_os = "linux")]
mod operator;

use crate::service::Services;
use ripple_wire::{
    demo::{MAX_TEXT_BYTES, USERS},
    pb,
};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

pub(crate) const SIGN_IN_CODE: &str = "123456";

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

pub(crate) fn start(media_dir: Option<PathBuf>, direct: bool) -> io::Result<Services> {
    #[cfg(target_os = "linux")]
    if operator::configured()? {
        if direct {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Choose either --demo-direct or RIPPLE_DEMO_CODE_DIR",
            ));
        }
        return build_with_storage(media_dir, operator::deliver);
    }
    if direct {
        // Only delivery changes. AuthService still requires a live, connection-bound challenge.
        return build_with_storage(media_dir, |_, _| Ok(()));
    }
    let test_pipe =
        std::env::var("RIPPLE_DEMO_ALLOW_PIPE").as_deref() == Ok("1") && stderr_is_pipe();
    if !io::stderr().is_terminal() && !test_pipe {
        return Err(io::Error::other(
            "Demo requires an interactive server console. Do not redirect stderr.",
        ));
    }

    build_with_storage(media_dir, print_code)
}

fn build_with_storage(
    media_dir: Option<PathBuf>,
    deliver: fn(&pb::Account, &str) -> io::Result<()>,
) -> io::Result<Services> {
    let services = build(deliver)?;
    match media_dir {
        Some(directory) => services.with_mysql(directory),
        None => Ok(services),
    }
}

fn print_code(account: &pb::Account, code: &str) -> io::Result<()> {
    let profile = account
        .profile
        .as_ref()
        .ok_or_else(|| io::Error::other("Missing profile"))?;
    writeln!(
        io::stderr().lock(),
        "[demo] {} verification code: {code}",
        profile.nickname
    )
}

fn build(deliver: fn(&pb::Account, &str) -> io::Result<()>) -> io::Result<Services> {
    let accounts = USERS.map(|user| pb::Account {
        email: user.email.into(),
        profile: Some(pb::User {
            user_id: user.id,
            nickname: user.name.into(),
            revision: 1,
            ..Default::default()
        }),
    });
    Services::private_chat(
        accounts,
        MAX_TEXT_BYTES,
        || Ok(SIGN_IN_CODE.into()),
        deliver,
    )
}

#[cfg(test)]
pub(crate) fn server() -> Services {
    start(None, true).unwrap()
}
