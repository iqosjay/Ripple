//! The SSH operator listens for a single account before a login is requested.
//! No receiver means no challenge, even when stderr is a terminal.

use ripple_wire::{demo::USERS, pb};
use std::{
    env, fs, io,
    os::unix::{fs::MetadataExt, net::UnixDatagram},
    path::{Path, PathBuf},
};

const DIRECTORY: &str = "RIPPLE_DEMO_CODE_DIR";

fn check_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !path.is_absolute()
        || !metadata.is_dir()
        || metadata.uid() != fs::metadata("/proc/self")?.uid()
        || metadata.mode() & 0o077 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Demo operator requires a private runtime directory owned by the service",
        ));
    }
    Ok(())
}

pub(super) fn configured() -> io::Result<bool> {
    let Some(directory) = env::var_os(DIRECTORY) else {
        return Ok(false);
    };
    check_directory(Path::new(&directory))?;
    Ok(true)
}

pub(super) fn deliver(account: &pb::Account, code: &str) -> io::Result<()> {
    let directory = env::var_os(DIRECTORY)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("Missing demo operator directory"))?;
    let user_id = account
        .profile
        .as_ref()
        .ok_or_else(|| io::Error::other("Missing demo profile"))?
        .user_id;
    send(&directory, user_id, code)
}

fn send(directory: &Path, user_id: i32, code: &str) -> io::Result<()> {
    check_directory(directory)?;
    if !USERS.iter().any(|user| user.id == user_id) {
        return Err(io::Error::other("Unknown demo user"));
    }
    let sender = UnixDatagram::unbound()?;
    sender.set_nonblocking(true)?;
    sender.send_to(code.as_bytes(), directory.join(format!("{user_id}.sock")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    #[test]
    fn requires_private_directory_and_matching_listener() -> io::Result<()> {
        let dir = env::temp_dir().join(format!("ripple-{}", uuid::Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let endpoint = dir.join("1001.sock");
        let reader = UnixDatagram::bind(&endpoint)?;
        reader.set_nonblocking(true)?;
        assert!(send(&dir, 1002, "test").is_err());
        assert!(send(&dir, 0, "test").is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o750))?;
        assert!(send(&dir, 1001, "test").is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        send(&dir, 1001, "test")?;
        let mut buf = [0; 16];
        let size = reader.recv(&mut buf)?;
        assert_eq!(&buf[..size], b"test");
        drop(reader);
        fs::remove_file(endpoint)?;
        fs::remove_dir(dir)
    }
}
