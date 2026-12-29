//! Open only a verified local file. Sender-provided names never reach the shell.
use std::io;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub(crate) use linux::check_preview;
#[cfg(target_os = "linux")]
use linux::open;
#[cfg(windows)]
use windows::open;
#[cfg(windows)]
pub(crate) use windows::{confirm, pick, pick_photo};

fn kind(mime: &str) -> Option<(&'static str, &'static str)> {
    Some(match mime {
        "image/jpeg" => (crate::strings::photo(), "jpg"),
        "video/mp4" => (crate::strings::video(), "mp4"),
        "audio/mp4" => (crate::strings::audio(), "m4a"),
        "audio/mpeg" => (crate::strings::audio(), "mp3"),
        "audio/wav" => (crate::strings::audio(), "wav"),
        "audio/flac" => (crate::strings::audio(), "flac"),
        "audio/opus" => (crate::strings::audio(), "opus"),
        "audio/ogg" => (crate::strings::audio(), "ogg"),
        "audio/aac" => (crate::strings::audio(), "aac"),
        "audio/webm" => (crate::strings::audio(), "webm"),
        "audio/3gpp" => (crate::strings::audio(), "3gp"),
        _ => return None,
    })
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

pub(crate) async fn show(mime: String, bytes: Vec<u8>) -> String {
    let result = tokio::task::spawn_blocking(move || {
        let (_, ext) = kind(&mime)
            .filter(|(_, ext)| matches_type(ext, &bytes))
            .ok_or_else(|| io::Error::other(crate::strings::bad_format()))?;
        open(ext, &bytes)
    })
    .await;
    match result {
        #[cfg(windows)]
        Ok(Ok(())) => String::new(),
        #[cfg(target_os = "linux")]
        Ok(Ok(status)) => linux::wait_for_launch(status).await,
        Ok(Err(error)) => format!("{} · {error}", crate::strings::cannot_open()),
        Err(_) => crate::strings::cannot_open().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_types_are_local_and_content_checked() {
        assert_eq!(kind("image/jpeg").unwrap().1, "jpg");
        assert_eq!(kind("video/mp4").unwrap().1, "mp4");
        assert_eq!(kind("audio/mp4").unwrap().1, "m4a");
        assert!(kind("application/octet-stream").is_none());
        assert!(kind("audio/bat").is_none());
        assert!(!matches_type("jpg", b"MZ"));
        assert!(!matches_type("mp4", b"some data"));
        assert!(!matches_type("wav", b"RIFF1234AVI "));
        assert!(matches_type("wav", b"RIFF1234WAVE"));
    }
}
