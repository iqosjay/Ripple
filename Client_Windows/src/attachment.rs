//! Send only files explicitly selected by the operator. Do not publish a local path.
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

use aws_lc_rs::digest;
use image::{
    codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageReader, Limits, RgbImage,
};
use lofty::{file::AudioFile, probe::Probe};
use pb::message_body::Content;
use ripple_wire::pb::{
    self, download_chunk_request::Source, request::Payload as Request,
    response::Payload as Response, Method,
};
use std::{
    fs::OpenOptions,
    io::{self, Write},
};
use uuid::Uuid;

const MAX: u64 = 16 * 1024 * 1024;
pub(crate) type Prepared = Result<Upload, &'static str>;

enum Kind {
    Image(u32, u32),
    Voice(u64),
    Round,
    Avatar,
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

pub(crate) fn thumbnail(data: &[u8]) -> Option<RgbImage> {
    Some(
        decode(data, 2048)?
            .resize_exact(16, 16, FilterType::Triangle)
            .to_rgb8(),
    )
}

fn picture(data: &[u8], avatar: bool) -> Prepared {
    let photo = decode(data, 8192).ok_or("无法读取图片，请选用 JPEG、PNG 或 WebP")?;
    let photo = if avatar {
        let size = 512.min(photo.width()).min(photo.height());
        photo.resize_to_fill(size, size, FilterType::Lanczos3)
    } else if photo.width() > 4096 || photo.height() > 4096 {
        photo.resize(4096, 4096, FilterType::Lanczos3)
    } else {
        photo
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 88)
        .encode_image(&photo.to_rgb8())
        .map_err(|_| "JPEG 编码失败")?;
    if bytes.len() as u64 > MAX || avatar && bytes.len() > 1024 * 1024 {
        return Err("编码后的图片过大");
    }
    Ok(Upload {
        data: bytes,
        mime: "image/jpeg",
        name: if avatar { "avatar.jpg" } else { "photo.jpg" },
        kind: if avatar {
            Kind::Avatar
        } else {
            Kind::Image(photo.width(), photo.height())
        },
    })
}

fn prepare(path: &Path, avatar: bool) -> Prepared {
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
    if avatar || image::guess_format(&data).is_ok() {
        return picture(&data, avatar);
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
        name,
        mime,
        kind: Kind::Voice(duration),
    })
}

pub(crate) async fn load(path: &str, avatar: bool) -> io::Result<Prepared> {
    let path = path.trim().trim_matches('"').to_owned();
    Ok(tokio::task::spawn_blocking(move || prepare(Path::new(&path), avatar)).await?)
}

impl Upload {
    pub(crate) fn preview(&self) -> Option<RgbImage> {
        thumbnail(&self.data)
    }
}

fn unexpected() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid attachment response")
}

pub(crate) enum Publication {
    Avatar(Vec<u8>),
    Message(Content),
}

pub(crate) async fn publish(
    item: Upload,
    mut call: impl AsyncFnMut(Method, Request) -> io::Result<Response>,
) -> io::Result<Result<Publication, pb::Error>> {
    let purpose = if matches!(item.kind, Kind::Avatar) {
        pb::FilePurpose::UserAvatar
    } else {
        pb::FilePurpose::Chat
    };
    let size = item.data.len() as u64;
    let hash = digest::digest(&digest::SHA256, &item.data)
        .as_ref()
        .to_vec();
    let start = pb::BeginUploadRequest {
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        purpose: purpose as i32,
        name: item.name.into(),
        mime_type: item.mime.into(),
        size_bytes: size,
        sha256: hash.clone(),
    };
    let id = match call(Method::BeginUpload, Request::BeginUpload(start)).await? {
        Response::BeginUpload(reply)
            if reply.next_offset == 0
                && reply.chunk_bytes == 65536
                && reply.upload_id.len() == 16 =>
        {
            reply.upload_id
        }
        Response::Error(err) => return Ok(Err(err)),
        _ => return Err(unexpected()),
    };
    let mut offset = 0;
    for part in item.data.chunks(65536) {
        let chunk = pb::UploadChunkRequest {
            upload_id: id.clone(),
            offset,
            data: part.to_vec(),
        };
        offset += part.len() as u64;
        match call(Method::UploadChunk, Request::UploadChunk(chunk)).await? {
            Response::UploadChunk(reply) if reply.next_offset == offset => {}
            Response::Error(err) => return Ok(Err(err)),
            _ => return Err(unexpected()),
        }
    }
    let finish = pb::FinishUploadRequest { upload_id: id };
    let file = match call(Method::FinishUpload, Request::FinishUpload(finish)).await? {
        Response::FinishUpload(reply) => reply
            .file
            .filter(|f| {
                f.file_id.len() == 16
                    && f.name == item.name
                    && f.mime_type == item.mime
                    && f.sha256 == hash
                    && f.size_bytes == size
            })
            .ok_or_else(unexpected)?,
        Response::Error(err) => return Ok(Err(err)),
        _ => return Err(unexpected()),
    };
    let content = match item.kind {
        Kind::Avatar => return Ok(Ok(Publication::Avatar(file.file_id))),
        Kind::Image(width, height) => Content::Image(pb::ImageContent {
            image: Some(file),
            thumbnail: None,
            width,
            height,
        }),
        Kind::Voice(duration_ms) => Content::Audio(pb::AudioContent {
            file: Some(file),
            duration_ms,
        }),
        Kind::Round => Content::File(file),
    };
    Ok(Ok(Publication::Message(content)))
}

const CHUNK_BYTES: u64 = 65_536;

pub(crate) fn describe(content: Content) -> io::Result<(pb::FileInfo, String)> {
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
    if file.file_id.len() != 16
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

// The sender's file name is never interpreted as a Windows path.
pub(crate) fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut output = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(error) = output.write_all(data).and_then(|_| output.flush()) {
        drop(output);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

pub(crate) async fn download(
    file: &pb::FileInfo,
    source: Source,
    mut call: impl AsyncFnMut(Method, Request) -> io::Result<Response>,
) -> io::Result<Result<Vec<u8>, String>> {
    if !(1..=MAX).contains(&file.size_bytes) || file.file_id.len() != 16 || file.sha256.len() != 32
    {
        return Err(unexpected());
    }
    let mut bytes = Vec::with_capacity(file.size_bytes as usize);
    while (bytes.len() as u64) < file.size_bytes {
        let offset = bytes.len() as u64;
        let length = CHUNK_BYTES.min(file.size_bytes - offset) as u32;
        let request = pb::DownloadChunkRequest {
            file_id: file.file_id.clone(),
            offset,
            length,
            source: Some(source),
        };
        let chunk = match call(Method::DownloadChunk, Request::DownloadChunk(request)).await? {
            Response::DownloadChunk(chunk) => chunk,
            Response::Error(error) => {
                return Ok(Err(format!(
                    "无法下载附件 · {}",
                    error.code().as_str_name()
                )));
            }
            _ => return Err(unexpected()),
        };
        if chunk.offset != offset
            || chunk.data.len() != length as usize
            || chunk.eof != (offset + length as u64 == file.size_bytes)
        {
            return Err(unexpected());
        }
        bytes.extend_from_slice(&chunk.data);
    }
    if digest::digest(&digest::SHA256, &bytes).as_ref() != file.sha256 {
        return Ok(Err("附件完整性校验失败".to_owned()));
    }
    Ok(Ok(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centers_a_square_and_checks_inbound_image_bounds() {
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&RgbImage::new(96, 48))
            .unwrap();
        let upload = picture(&jpeg, true).unwrap();
        assert_eq!(upload.preview().unwrap().dimensions(), (16, 16));
        assert_eq!(decode(&upload.data, 48).unwrap().width(), 48);
        assert!(decode(&upload.data, 47).is_none());
        assert!(picture(b"not a picture", true).is_err());
    }
}
