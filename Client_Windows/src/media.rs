//! Send only files explicitly selected by the operator. Do not publish a local path.
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

use crate::model::{Attachment, Photo};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageReader, Limits};
use lofty::{file::AudioFile, probe::Probe};
use ripple_client_core::{Client, Status};
const MAX: u64 = 16 * 1024 * 1024;
type Prepared = Result<Upload, &'static str>;

enum Kind {
    Image(u32, u32),
    Voice(u64),
    Round,
}

struct Upload {
    data: Vec<u8>,
    mime: &'static str,
    kind: Kind,
}

pub(crate) fn decode(data: &[u8], max: u32) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(max);
    limits.max_image_height = Some(max);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

fn picture(data: &[u8]) -> Prepared {
    let photo = decode(data, 8192).ok_or("无法读取图片，请选用 JPEG、PNG 或 WebP")?;
    let photo = if photo.width() > 4096 || photo.height() > 4096 {
        photo.resize(4096, 4096, FilterType::Lanczos3)
    } else {
        photo
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 88)
        .encode_image(&photo.to_rgb8())
        .map_err(|_| "JPEG 编码失败")?;
    if bytes.len() as u64 > MAX {
        return Err("编码后的图片过大");
    }
    Ok(Upload {
        data: bytes,
        mime: "image/jpeg",

        kind: Kind::Image(photo.width(), photo.height()),
    })
}

fn prepare(path: &Path) -> Prepared {
    let file = File::open(path).map_err(|_| "无法打开本地文件")?;
    let meta = file.metadata().map_err(|_| "无法读取文件信息")?;
    if !meta.is_file() || !(1..=MAX).contains(&meta.len()) {
        return Err("请选择不超过 16 MiB 的非空文件");
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| "无法读取文件")?;
    if data.len() as u64 != meta.len() {
        return Err("文件已改变，请重试");
    }
    if image::guess_format(&data).is_ok() {
        return picture(&data);
    }
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let (_, mime) = match ext.as_str() {
        "mp4" if data.get(4..8) == Some(b"ftyp") => {
            return Ok(Upload {
                data,

                mime: "video/mp4",
                kind: Kind::Round,
            })
        }
        "mp3" => ("audio.mp3", "audio/mpeg"),
        "m4a" => ("audio.m4a", "audio/mp4"),
        "wav" => ("audio.wav", "audio/wav"),
        "ogg" => ("audio.ogg", "audio/ogg"),
        "opus" => ("audio.opus", "audio/opus"),
        "flac" => ("audio.flac", "audio/flac"),
        _ => return Err("请选择图片、音频或 MP4 视频"),
    };
    let audio = Probe::new(Cursor::new(&data))
        .guess_file_type()
        .ok()
        .and_then(|reader| reader.read().ok())
        .ok_or("音频格式不受支持")?;
    let duration = audio.properties().duration().as_millis() as u64;
    if duration == 0 {
        return Err("无法读取音频时长");
    }
    Ok(Upload {
        data,
        mime,
        kind: Kind::Voice(duration),
    })
}

pub fn kind(mime: &str) -> Option<(&'static str, &'static str, &'static str)> {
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

fn matches_type(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "jpg" => bytes.starts_with(&[0xff, 0xd8, 0xff]) && decode(bytes, 4096).is_some(),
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

pub fn send(c: &mut Client, peer: i32, op: &[u8], item: &Attachment) -> Result<(), Status> {
    let upload = match item {
        Attachment::File(file) => prepare(file),
        Attachment::Bitmap(data) => picture(data),
    }
    .map_err(|_| Status::Invalid)?;
    let (w, h, ms) = match upload.kind {
        Kind::Image(w, h) => (w as i32, h as i32, 0),
        Kind::Voice(duration) => (0, 0, duration as i64),
        Kind::Round => (0, 0, 0),
    };
    c.send_media(peer, op, &upload.data, upload.mime, w, h, ms)
}
pub fn avatar(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = vec![];
    File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX {
        return None;
    }
    let im = decode(&bytes, 8192)?.resize_to_fill(384, 384, FilterType::Lanczos3);
    let mut result = vec![];
    JpegEncoder::new_with_quality(&mut result, 85)
        .encode_image(&im.to_rgb8())
        .ok()?;
    (result.len() <= 256 * 1024).then_some(result)
}
pub fn pixels(data: &[u8], limit: u32, round: bool) -> Option<Photo> {
    let im = decode(data, 4096)?;
    let im = if round {
        im.resize_to_fill(limit, limit, FilterType::Triangle)
    } else {
        im.thumbnail(limit, limit)
    };
    let (width, height) = (im.width(), im.height());
    let mut rgba = im.to_rgba8();
    for (x, y, p) in rgba.enumerate_pixels_mut() {
        let a = if round {
            let r = width as f32 * 0.5;
            let dist = (x as f32 + 0.5 - r).hypot(y as f32 + 0.5 - r);
            ((r + 0.5 - dist).clamp(0., 1.) * p[3] as f32) as u8
        } else {
            p[3]
        };
        p.0.swap(0, 2);
        p[3] = a;
        for n in 0..3 {
            p[n] = (p[n] as u16 * a as u16 / 255) as u8
        }
    }
    Some(Photo {
        width,
        height,
        pixels: rgba.into_vec(),
    })
}
pub fn save(bytes: &[u8], mime: &str, path: &Path) -> Result<(), Status> {
    use std::io::Write;
    let (_, _, ext) = kind(mime)
        .filter(|(_, _, ext)| matches_type(ext, bytes))
        .ok_or(Status::Invalid)?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return Err(Status::Invalid);
    }
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|_| Status::Unavailable)?;
    file.write_all(bytes).map_err(|_| Status::Unavailable)
}
pub fn view(bytes: &[u8], mime: &str) -> Result<(), Status> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (_, _, ext) = kind(mime).ok_or(Status::Invalid)?;
    let dir = crate::storage::endpoint()
        .map_err(|_| Status::Unavailable)?
        .2
        .join("Preview");
    std::fs::create_dir_all(&dir).map_err(|_| Status::Unavailable)?;
    let name: String = ripple_client_core::operation()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = dir.join(format!("{name}.{ext}"));
    save(bytes, mime, &file)?;
    let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            windows_sys::w!("open"),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        let _ = std::fs::remove_file(file);
        return Err(Status::Unavailable);
    }
    Ok(())
}
pub fn purge_previews() {
    let Ok((_, _, root)) = crate::storage::endpoint() else {
        return;
    };
    let dir = root.join("Preview");
    if let Ok(list) = std::fs::read_dir(dir) {
        for item in list.flatten() {
            if item.file_type().is_ok_and(|t| t.is_file())
                && item
                    .path()
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                let _ = std::fs::remove_file(item.path());
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_rejects_arbitrary_content() {
        assert!(kind("application/x-msdownload").is_none());
        assert!(!matches_type("mp4", b"MZ"));
        assert!(decode(b"not an image", 384).is_none());
    }
}
