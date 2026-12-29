use crate::linux::{cli_dir, private_dir, xdg_dir};
use std::{
    env,
    ffi::OsStr,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};
use tokio::sync::oneshot;
use uuid::Uuid;

const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

fn opener() -> io::Result<PathBuf> {
    let display = ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()));
    resolve_opener(display, &env::var_os("PATH").unwrap_or_default())
}

fn resolve_opener(display: bool, path: &OsStr) -> io::Result<PathBuf> {
    if !display {
        return Err(io::Error::other(crate::strings::linux_no_gui()));
    }
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("xdg-open"))
        .find(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
        })
        .ok_or_else(|| io::Error::other(crate::strings::linux_no_viewer()))
}

pub(crate) fn check_preview(mime: &str) -> io::Result<()> {
    if super::kind(mime).is_none() {
        return Err(io::Error::other(crate::strings::linux_format()));
    }
    opener().map(|_| ())
}

fn cache(base: &Path, now: SystemTime) -> io::Result<PathBuf> {
    let dir = cli_dir(base)?.join("preview");
    private_dir(&dir)?;
    // A desktop application can consume the path after xdg-open has exited.
    for entry in fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        let ours = path
            .file_stem()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("preview-"))
            .is_some_and(|name| Uuid::parse_str(name).is_ok());
        if ours
            && entry.metadata().is_ok_and(|m| {
                m.is_file()
                    && m.modified()
                        .is_ok_and(|t| now.duration_since(t).unwrap_or_default() > MAX_AGE)
            })
        {
            let _ = fs::remove_file(path);
        }
    }
    Ok(dir)
}

pub(super) fn open(ext: &str, bytes: &[u8]) -> io::Result<oneshot::Receiver<bool>> {
    let opener = opener()?;
    let base = xdg_dir("XDG_CACHE_HOME", ".cache")?;
    let dir = cache(&base, SystemTime::now())?;
    let path = dir.join(format!("preview-{}.{ext}", Uuid::new_v4()));
    crate::attachment::write_new(&path, bytes)?;
    let (tx, rx) = oneshot::channel();
    let file = path.clone();
    // Some viewers keep xdg-open alive until their window closes. Reap the process
    // independently so the CLI can keep listening for events and exit promptly.
    let worker = std::thread::Builder::new().spawn(move || {
        let ok = Command::new(opener)
            .arg(&file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !ok {
            let _ = fs::remove_file(file);
        }
        let _ = tx.send(ok);
    });
    if let Err(error) = worker {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(rx)
}

pub(super) async fn wait_for_launch(status: oneshot::Receiver<bool>) -> String {
    match tokio::time::timeout(Duration::from_millis(500), status).await {
        Ok(Ok(true)) => String::new(),
        Ok(_) => crate::strings::linux_error().into(),
        Err(_) => crate::strings::linux_launched().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn cleanup_only_removes_old_preview_files_in_the_private_cache() {
        let base = env::temp_dir().join(Uuid::new_v4().to_string());
        let dir = cache(&base, SystemTime::now()).unwrap();
        let file = dir.join(format!("preview-{}.jpg", Uuid::new_v4()));
        let link = dir.join(format!("preview-{}.jpg", Uuid::new_v4()));
        let other = dir.join("other.jpg");
        crate::attachment::write_new(&file, b"preview").unwrap();
        fs::write(&other, b"other").unwrap();
        symlink(&other, &link).unwrap();
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
        let now = file.metadata().unwrap().modified().unwrap();
        cache(&base, now).unwrap();
        assert!(file.exists());
        cache(&base, now + MAX_AGE + Duration::from_secs(1)).unwrap();
        assert!(!file.exists());
        assert!(link.is_symlink());
        assert!(other.exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn unsupported_mime_rejected_before_launch() {
        assert!(check_preview("audio/unknown").is_err());
    }

    #[test]
    fn redirected_cache_subdirectories_are_rejected() {
        let base = env::temp_dir().join(Uuid::new_v4().to_string());
        let other = base.join("other");
        private_dir(&other).unwrap();
        symlink(&other, base.join("ripple")).unwrap();
        assert!(cache(&base, SystemTime::now()).is_err());
        assert!(!other.join("cli").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn headless_or_relative_path_does_not_launch_a_viewer() {
        let headless = resolve_opener(false, OsStr::new("/usr/bin")).unwrap_err();
        assert!(headless.to_string().contains("S 另存"));
        let missing = resolve_opener(true, OsStr::new(".::relative")).unwrap_err();
        assert_eq!(missing.to_string(), crate::strings::linux_no_viewer());
    }
}
