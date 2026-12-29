//! Private storage shared by the Linux session vault and the attachment viewer.
use std::{
    env,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(crate) fn xdg_dir(key: &str, fallback: &str) -> io::Result<PathBuf> {
    let absolute = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute(key)
        .or_else(|| absolute("HOME").map(|home| home.join(fallback)))
        .ok_or_else(|| io::Error::other(format!("Set {key} or HOME to an absolute path")))
}

fn owned(meta: &Metadata) -> bool {
    // geteuid has no preconditions and distinguishes the owner from the real uid under sudo.
    meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = path.symlink_metadata()?;
    if meta.is_dir() && owned(&meta) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "Ripple needs an owner-only directory (0700) at {}",
            path.display()
        ),
    ))
}

pub(crate) fn cli_dir(base: &Path) -> io::Result<PathBuf> {
    app_dir(base, "cli")
}

pub(crate) fn app_dir(base: &Path, name: &str) -> io::Result<PathBuf> {
    // Validate each application-owned component before creating anything below it.
    let root = base.join("ripple");
    private_dir(&root)?;
    let directory = root.join(name);
    private_dir(&directory)?;
    Ok(directory)
}

pub(crate) fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
    options
}

pub(crate) fn check_file(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    if meta.is_file() && meta.nlink() == 1 && owned(&meta) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Ripple requires private session files (0600) without links",
    ))
}
