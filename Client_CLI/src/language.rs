//! Only interactive terminals opt in. Pipes keep the original prompt and line protocol.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        OnceLock,
    },
};

use crate::strings as t;

pub(crate) const TAGS: [&str; 6] = ["system", "en", "zh-CN", "zh-TW", "ja", "ko"];
static CHOICE: AtomicUsize = AtomicUsize::new(usize::MAX);

pub(crate) fn name(index: usize) -> &'static str {
    match index {
        1 => "English",
        2 => "简体中文",
        3 => "繁體中文",
        4 => "日本語",
        5 => "한국어",
        _ => t::system(),
    }
}

fn resolve(tag: &str) -> usize {
    let tag = tag
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut parts = tag.split(['-', '_']);
    match parts.next() {
        Some("zh") if parts.any(|p| matches!(p, "hant" | "tw" | "mo" | "hk")) => 3,
        Some("zh") => 2,
        Some("ja") => 4,
        Some("ko") => 5,
        _ => 1,
    }
}

#[cfg(windows)]
fn system_tag() -> String {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    // The UI language can differ from the user's regional date and number formats.
    let size = unsafe {
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            name.as_mut_ptr(),
            name.len() as i32,
            0,
        )
    };
    if size <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&name[..size as usize - 1])
}

#[cfg(target_os = "linux")]
fn system_tag() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}

pub(crate) fn selected() -> usize {
    match CHOICE.load(Ordering::Relaxed) {
        usize::MAX => 0,
        index => index,
    }
}

pub(crate) fn column(fallback: usize) -> usize {
    static SYSTEM: OnceLock<usize> = OnceLock::new();
    match CHOICE.load(Ordering::Relaxed) {
        usize::MAX => fallback,
        0 => *SYSTEM.get_or_init(|| resolve(&system_tag()) - 1),
        index => index - 1,
    }
}

#[cfg(windows)]
fn directory() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(io::ErrorKind::NotFound)?;
    let dir = base.join("Ripple").join("CLI");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(target_os = "linux")]
fn directory() -> io::Result<PathBuf> {
    crate::linux::cli_dir(&crate::linux::xdg_dir("XDG_CONFIG_HOME", ".config")?)
}

fn read(dir: &Path) -> io::Result<usize> {
    let path = dir.join("language");
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 16 {
        return Ok(0);
    }
    let mut tag = String::new();
    File::open(path)?.take(17).read_to_string(&mut tag)?;
    Ok(TAGS
        .iter()
        .position(|&s| s == tag.trim())
        .unwrap_or_default())
}

fn write(dir: &Path, index: usize) -> io::Result<()> {
    let tag = TAGS.get(index).ok_or(io::ErrorKind::InvalidInput)?;
    let temp = dir.join(format!("language-{}.tmp", uuid::Uuid::new_v4()));
    #[cfg(target_os = "linux")]
    let mut options = crate::linux::private_options();
    #[cfg(windows)]
    let mut options = fs::OpenOptions::new();
    let mut file = options.write(true).create_new(true).open(&temp)?;
    let result = (|| {
        file.write_all(tag.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, dir.join("language"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

pub(crate) fn initialize() {
    let index = directory().and_then(|dir| read(&dir)).unwrap_or_default();
    CHOICE.store(index, Ordering::Relaxed);
}

pub(crate) fn select(index: usize) -> io::Result<()> {
    write(&directory()?, index)?;
    CHOICE.store(index, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_locale_resolves_scripts_regions_and_posix_suffixes() {
        for (tag, want) in [
            ("en-US", 1),
            ("zh_Hans_CN.UTF-8", 2),
            ("zh-Hant", 3),
            ("zh-MO", 3),
            ("zh-HK", 3),
            ("zh_TW", 3),
            ("ja_JP", 4),
            ("ko_KR", 5),
            ("C.UTF-8", 1),
        ] {
            assert_eq!(resolve(tag), want);
        }
    }

    #[test]
    fn preference_round_trips_without_an_account() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        for index in 0..TAGS.len() {
            write(&dir, index).unwrap();
            assert_eq!(read(&dir).unwrap(), index);
        }
        assert!(write(&dir, TAGS.len()).is_err());
        fs::write(dir.join("language"), "unknown").unwrap();
        assert_eq!(read(&dir).unwrap(), 0);
        fs::remove_file(dir.join("language")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
