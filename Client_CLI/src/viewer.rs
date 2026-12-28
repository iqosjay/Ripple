//! Open only a verified local file. Sender-provided names never reach the shell.
use ripple_client_core::pb::FileInfo;
use std::{
    ffi::OsStr,
    fs, io,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    time::{Duration, SystemTime},
};
use uuid::Uuid;
use windows_sys::Win32::UI::{
    Controls::Dialogs::{
        GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
    Shell::ShellExecuteW,
    WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
        SW_SHOWNORMAL,
    },
};

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

pub(crate) fn pick() -> Option<String> {
    let filter=wide("图片、音频和视频\0*.jpg;*.jpeg;*.png;*.webp;*.mp3;*.wav;*.ogg;*.opus;*.flac;*.m4a;*.mp4\0图片\0*.jpg;*.jpeg;*.png;*.webp\0音频\0*.mp3;*.wav;*.ogg;*.opus;*.flac;*.m4a\0视频\0*.mp4\0");
    let title = wide("Ripple · 选择要发送的附件（最多 16 MiB）");
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_NOCHANGEDIR
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | OFN_EXPLORER,
        ..Default::default()
    };
    // The Unicode buffers stay allocated throughout the modal call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    String::from_utf16(&path[..path.iter().position(|&v| v == 0)?]).ok()
}

fn kind(mime: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match mime {
        "image/jpeg" => ("图片", "图片查看器", "jpg"),
        "video/mp4" => ("视频", "视频播放器", "mp4"),
        "audio/mp4" => ("音频", "音频播放器", "m4a"),
        "audio/mpeg" => ("音频", "音频播放器", "mp3"),
        "audio/wav" => ("音频", "音频播放器", "wav"),
        "audio/flac" => ("音频", "音频播放器", "flac"),
        "audio/opus" => ("音频", "音频播放器", "opus"),
        "audio/ogg" => ("音频", "音频播放器", "ogg"),
        "audio/aac" => ("音频", "音频播放器", "aac"),
        "audio/webm" => ("音频", "音频播放器", "webm"),
        "audio/3gpp" => ("音频", "音频播放器", "3gp"),
        _ => return None,
    })
}

pub(crate) fn confirm(file: &FileInfo) -> bool {
    let Some((name, app, _)) = kind(&file.mime_type) else {
        return false;
    };
    let title = wide("Ripple · 打开附件");
    let question=wide(format!("是否使用系统默认的{app}打开这条{name}消息？\n\n大小为 {:.1} KiB。仅打开来自可信联系人的附件。", file.size_bytes as f64 / 1024.0));
    // A terminal may be hosted by Windows Terminal without an owned top-level HWND.
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            question.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_SETFOREGROUND,
        ) == IDYES
    }
}

fn matches_type(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "jpg" => {
            bytes.starts_with(&[0xff, 0xd8, 0xff])
                && crate::attachment::decode(bytes, 4096).is_some()
        }
        "m4a" | "mp4" | "3gp" => bytes.get(4..8) == Some(b"ftyp"),
        "wav" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"),
        "opus" | "ogg" => bytes.starts_with(b"OggS"),
        "flac" => bytes.starts_with(b"fLaC"),
        "webm" => bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "mp3" | "aac" => {
            bytes.starts_with(b"ID3") || matches!(bytes,[0xff, b,..] if b & 0xe0 == 0xe0)
        }
        _ => false,
    }
}

fn cache() -> io::Result<PathBuf> {
    let root = PathBuf::from(
        std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("LOCALAPPDATA unavailable"))?,
    );
    if !root.is_absolute() {
        return Err(io::Error::other("Invalid profile path"));
    }
    let dir = root.join("Ripple").join("Preview");
    fs::create_dir_all(&dir)?;
    let now = SystemTime::now();
    for item in fs::read_dir(&dir)?.flatten() {
        let path = item.path();
        if path
            .file_stem()
            .and_then(OsStr::to_str)
            .is_some_and(|name| Uuid::parse_str(name).is_ok())
            && item.metadata().is_ok_and(|m| {
                m.is_file()
                    && m.modified().is_ok_and(|t| {
                        now.duration_since(t).unwrap_or_default() > Duration::from_secs(86400)
                    })
            })
        {
            let _ = fs::remove_file(path);
        }
    }
    Ok(dir)
}

fn open(mime: &str, bytes: &[u8]) -> io::Result<()> {
    let (_, _, ext) = kind(mime)
        .filter(|(_, _, ext)| matches_type(ext, bytes))
        .ok_or_else(|| io::Error::other("附件格式校验失败"))?;
    let path = cache()?.join(format!("{}.{ext}", Uuid::new_v4()));
    crate::attachment::write_new(&path, bytes)?;
    let verb = wide("open");
    let file = wide(&path);
    // Use only the default file association. No command interpreter, shell arguments or remote path.
    let status = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if status as isize <= 32 {
        let _ = fs::remove_file(path);
        return Err(io::Error::other("请检查系统默认查看器或播放器设置"));
    }
    Ok(())
}

pub(crate) async fn show(mime: String, bytes: Vec<u8>) -> String {
    match tokio::task::spawn_blocking(move || open(&mime, &bytes)).await {
        Ok(Ok(())) => String::new(),
        Ok(Err(error)) => format!("无法打开附件 · {error}"),
        Err(_) => "无法打开附件".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_types_are_local_and_content_checked() {
        assert_eq!(kind("image/jpeg").unwrap().2, "jpg");
        assert_eq!(kind("video/mp4").unwrap().2, "mp4");
        assert_eq!(kind("audio/mp4").unwrap().2, "m4a");
        assert!(kind("application/octet-stream").is_none());
        assert!(kind("audio/bat").is_none());
        assert!(!matches_type("jpg", b"MZ"));
        assert!(!matches_type("mp4", b"some data"));
        assert!(!matches_type("wav", b"RIFF1234AVI "));
        assert!(matches_type("wav", b"RIFF1234WAVE"));
    }
}
