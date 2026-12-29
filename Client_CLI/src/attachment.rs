//! Send only files explicitly selected by the operator. Do not publish a local path.
use std::{
    fs::OpenOptions,
    io::{Cursor, Read},
    path::Path,
};

use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageReader, Limits};
use lofty::{file::AudioFile, probe::Probe};
use ripple_client_core::rl::{self, request::Payload as Request, response::Payload as Response};
use ripple_client_core::{operation, valid_uuid, ChatUpload};
use rl::message_body::Content;
use std::io::{self, Write};
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

const MAX: u64 = 16 * 1024 * 1024;
#[cfg(target_os = "linux")]
#[path = "desktop_media.rs"]
pub mod desktop;
pub(crate) type Prepared = Result<Upload, &'static str>;

enum Kind {
    Image(u32, u32),
    Voice(u64),
    Round,
}

pub(crate) struct Upload {
    data: Vec<u8>,
    name: &'static str,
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
    let photo = decode(data, 8192).ok_or(crate::strings::invalid_photo())?;
    let photo = if photo.width() > 4096 || photo.height() > 4096 {
        photo.resize(4096, 4096, FilterType::Lanczos3)
    } else {
        photo
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 88)
        .encode_image(&photo.to_rgb8())
        .map_err(|_| crate::strings::jpeg_error())?;
    if bytes.len() as u64 > MAX {
        return Err(crate::strings::photo_too_large());
    }
    Ok(Upload {
        data: bytes,
        mime: "image/jpeg",
        name: "photo.jpg",
        kind: Kind::Image(photo.width(), photo.height()),
    })
}

pub(crate) fn read_local(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut options = OpenOptions::new();
    // A named pipe must not stall the chat before the regular-file check.
    #[cfg(target_os = "linux")]
    options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    let file = options
        .read(true)
        .open(path)
        .map_err(|_| crate::strings::open_failed())?;
    let meta = file.metadata().map_err(|_| crate::strings::stat_failed())?;
    if !meta.is_file() || !(1..=MAX).contains(&meta.len()) {
        return Err(crate::strings::file_limit());
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| crate::strings::read_failed())?;
    if data.len() as u64 != meta.len() {
        return Err(crate::strings::file_changed());
    }
    Ok(data)
}

fn prepare(path: &Path) -> Prepared {
    let data = read_local(path)?;
    if image::guess_format(&data).is_ok() {
        return picture(&data);
    }
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let (name, mime) = match ext.as_str() {
        "mp4" if data.get(4..8) == Some(b"ftyp") => {
            return Ok(Upload {
                data,
                name: "round.mp4",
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
        _ => return Err(crate::strings::media_types()),
    };
    let audio = Probe::new(Cursor::new(&data))
        .guess_file_type()
        .ok()
        .and_then(|reader| reader.read().ok())
        .ok_or(crate::strings::audio_error())?;
    let duration = audio.properties().duration().as_millis() as u64;
    if duration == 0 {
        return Err(crate::strings::audio_duration());
    }
    Ok(Upload {
        data,
        name,
        mime,
        kind: Kind::Voice(duration),
    })
}

pub(crate) async fn load(path: &str) -> io::Result<Prepared> {
    let path = path.trim().trim_matches('"').to_owned();
    Ok(tokio::task::spawn_blocking(move || prepare(Path::new(&path))).await?)
}

fn unexpected() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid attachment response")
}

impl Upload {
    pub(crate) fn stage(&self, conversation: i64) -> io::Result<ChatUpload<'_>> {
        ChatUpload::new(conversation, &operation(), &self.data, self.name, self.mime)
            .map_err(crate::connection_error)
    }

    pub(crate) fn content(self, file: rl::FileInfo) -> Content {
        match self.kind {
            Kind::Image(width, height) => Content::Image(rl::ImageContent {
                image: Some(file),
                thumbnail: None,
                width,
                height,
            }),
            Kind::Voice(duration_ms) => Content::Audio(rl::AudioContent {
                file: Some(file),
                duration_ms,
            }),
            Kind::Round => Content::File(file),
        }
    }
}

pub(crate) async fn publish(
    upload: &ChatUpload<'_>,
    mut call: impl AsyncFnMut(Request) -> io::Result<Response>,
) -> io::Result<Result<rl::FileInfo, rl::Error>> {
    let start = upload.declaration().clone();
    let id = match call(Request::BeginUpload(start)).await? {
        Response::BeginUpload(reply)
            if reply.next_offset == 0
                && reply.chunk_bytes == 65536
                && valid_uuid(&reply.upload_id) =>
        {
            reply.upload_id
        }
        Response::Error(err) => return Ok(Err(err)),
        _ => return Err(unexpected()),
    };
    let mut offset = 0;
    for part in upload.data().chunks(65536) {
        let chunk = rl::UploadChunkRequest {
            upload_id: id.clone(),
            offset,
            data: part.to_vec(),
        };
        offset += part.len() as u64;
        match call(Request::UploadChunk(chunk)).await? {
            Response::UploadChunk(reply) if reply.next_offset == offset => {}
            Response::Error(err) => return Ok(Err(err)),
            _ => return Err(unexpected()),
        }
    }
    let finish = rl::FinishUploadRequest { upload_id: id };
    match call(Request::FinishUpload(finish)).await? {
        Response::FinishUpload(reply) => Ok(Ok(reply.file.ok_or_else(unexpected)?)),
        Response::Error(err) => Ok(Err(err)),
        _ => Err(unexpected()),
    }
}

pub(crate) fn describe(content: Content) -> io::Result<(rl::FileInfo, String)> {
    let (file, label) = match content {
        Content::Image(image)
            if (1..=4096).contains(&image.width) && (1..=4096).contains(&image.height) =>
        {
            (
                image.image.filter(|file| file.mime_type == "image/jpeg"),
                format!("Image {}x{}", image.width, image.height),
            )
        }
        Content::Audio(audio) if audio.duration_ms > 0 => (
            audio
                .file
                .filter(|file| file.mime_type.starts_with("audio/")),
            format!("Audio {} ms", audio.duration_ms),
        ),
        Content::File(file) if file.mime_type == "video/mp4" && file.name == "round.mp4" => {
            (Some(file), "MP4".to_owned())
        }
        _ => return Err(unexpected()),
    };
    let file = file.ok_or_else(unexpected)?;
    if !valid_uuid(&file.file_id)
        || !(1..=MAX).contains(&file.size_bytes)
        || file.sha256.len() != 32
        || file.mime_type.len() > 64
        || !file
            .mime_type
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-+.".contains(&b))
    {
        return Err(unexpected());
    }
    let label = format!("{label}, {}, {} bytes", file.mime_type, file.size_bytes);
    Ok((file, label))
}

// The sender's file name is never interpreted as a local path.
pub(crate) fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    #[cfg(target_os = "linux")]
    options.mode(0o600);
    let mut output = options.write(true).create_new(true).open(path)?;
    if let Err(error) = output.write_all(data).and_then(|_| output.flush()) {
        drop(output);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_inbound_image_bounds() {
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(96, 48))
            .unwrap();
        let upload = picture(&jpeg).unwrap();
        assert_eq!(decode(&upload.data, 96).unwrap().width(), 96);
        assert!(decode(&upload.data, 47).is_none());
        assert!(picture(b"not a picture").is_err());
    }
}
