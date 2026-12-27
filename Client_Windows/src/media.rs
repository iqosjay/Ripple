//! Send only files explicitly selected by the operator. Do not publish a local path.
use std::{
    collections::{HashSet, VecDeque},
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

use crate::model::{Attachment, Photo};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageReader, Limits};
use lofty::{file::AudioFile, probe::Probe};
use ripple_client_core::{pb, Client, Status};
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

fn prepare(item: &Attachment) -> Prepared {
    let path = match item {
        Attachment::Bitmap(data) => return picture(data),
        Attachment::File(path) => path,
    };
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

pub fn extension(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "video/mp4" => "mp4",
        "audio/mp4" => "m4a",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/flac" => "flac",
        "audio/opus" => "opus",
        "audio/ogg" => "ogg",
        "audio/aac" => "aac",
        "audio/webm" => "webm",
        "audio/3gpp" => "3gp",
        _ => return None,
    })
}

fn matches_type(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "jpg" | "png" | "webp" | "bmp" => {
            image::guess_format(bytes).is_ok_and(|format| format.extensions_str().contains(&ext))
                && decode(bytes, 4096).is_some()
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

pub fn send(c: &mut Client, peer: i32, op: &[u8], item: &Attachment) -> Result<(), Status> {
    let upload = prepare(item).map_err(|_| Status::Invalid)?;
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
    } else if im.width() > limit || im.height() > limit {
        im.thumbnail(limit, limit)
    } else {
        im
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
    let ext = extension(mime)
        .filter(|ext| matches_type(ext, bytes))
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
pub struct Clip {
    pub bytes: Arc<Vec<u8>>,
    pub mime: &'static str,
}

pub enum Preview {
    Image(Photo),
    Play(Clip),
}

pub const THUMB_EDGE: u32 = 448;

struct Original {
    key: pb::MessageKey,
    file: pb::FileInfo,
    bytes: Arc<Vec<u8>>,
}

// Encoded bytes stay in the current room only. Playback shares them with the poster decoder.
#[derive(Default)]
pub struct Originals(VecDeque<Original>);

impl Originals {
    pub fn get(&mut self, key: pb::MessageKey, file: &pb::FileInfo) -> Option<Arc<Vec<u8>>> {
        let index = self
            .0
            .iter()
            .position(|item| item.key == key && item.file == *file)?;
        let item = self.0.remove(index)?;
        let bytes = item.bytes.clone();
        self.0.push_back(item);
        Some(bytes)
    }

    pub fn insert(
        &mut self,
        key: pb::MessageKey,
        file: pb::FileInfo,
        data: Vec<u8>,
    ) -> Arc<Vec<u8>> {
        let bytes = Arc::new(data);
        self.0.retain(|item| item.key != key || item.file != file);
        let mut size = self.0.iter().map(|item| item.bytes.len()).sum::<usize>() + bytes.len();
        while self.0.len() >= 24 || size > MAX as usize {
            let Some(old) = self.0.pop_front() else {
                return bytes;
            };
            size -= old.bytes.len();
        }
        self.0.push_back(Original {
            key,
            file,
            bytes: bytes.clone(),
        });
        bytes
    }

    pub fn retain(&mut self, ids: &HashSet<i64>) {
        self.0.retain(|item| ids.contains(&item.key.message_id));
    }
}

pub fn thumbnail(id: usize, data: Arc<Vec<u8>>, mime: &str) -> crate::model::Event {
    use crate::model::Event;
    if mime.starts_with("image/") {
        return Event::Thumbnail(id, pixels(&data, THUMB_EDGE, false));
    }
    if mime == "video/mp4" {
        if let Some(Preview::Play(clip)) = preview(data, mime) {
            return Event::Poster(id, clip);
        }
    }
    Event::Thumbnail(id, None)
}

// Select a decoder by the actual container. Android recorders can tag AAC in M4A as raw AAC.
// Never pass a server-selected filename or arbitrary MIME string to the player.
fn playback_type(mime: &str, data: &[u8]) -> Option<&'static str> {
    if mime == "video/mp4" {
        return matches_type("mp4", data).then_some("video/mp4");
    }
    if !mime.starts_with("audio/") || extension(mime).is_none() {
        return None;
    }
    Some(if matches_type("m4a", data) {
        "audio/mp4"
    } else if matches_type("wav", data) {
        "audio/wav"
    } else if matches_type("ogg", data) {
        "audio/ogg"
    } else if matches_type("webm", data) {
        "audio/webm"
    } else if matches_type("flac", data) {
        "audio/flac"
    } else if matches!(data, [0xff, b, ..] if b & 0xf6 == 0xf0)
        || mime == "audio/aac" && data.starts_with(b"ID3")
    {
        "audio/aac"
    } else if matches_type("mp3", data) {
        "audio/mpeg"
    } else {
        return None;
    })
}

pub fn preview(data: impl Into<Arc<Vec<u8>>>, mime: &str) -> Option<Preview> {
    let data = data.into();
    if data.is_empty() || data.len() > MAX as usize {
        return None;
    }
    if mime.starts_with("image/") && extension(mime).is_some() {
        return pixels(&data, 4096, false).map(Preview::Image);
    }
    Some(Preview::Play(Clip {
        mime: playback_type(mime, &data)?,
        bytes: data,
    }))
}

pub fn preview_draft(item: &Attachment) -> Option<Preview> {
    let upload = prepare(item).ok()?;
    preview(upload.data, upload.mime)
}

// Remove legacy external-player files. In-app playback no longer creates these.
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
    fn preview_cache_matches_the_entire_message_and_descriptor() {
        let mut cache = Originals::default();
        let key = pb::MessageKey {
            conversation_id: 41,
            message_id: 7,
        };
        let file = pb::FileInfo {
            mime_type: "video/mp4".into(),
            ..Default::default()
        };
        let bytes = cache.insert(key, file.clone(), b"0000ftypisom".to_vec());
        assert!(Arc::ptr_eq(&bytes, &cache.get(key, &file).unwrap()));
        assert!(cache
            .get(
                pb::MessageKey {
                    conversation_id: 42,
                    ..key
                },
                &file
            )
            .is_none());
        let mut other = file.clone();
        other.sha256 = vec![1; 32];
        assert!(cache.get(key, &other).is_none());
        let crate::model::Event::Poster(12, clip) = thumbnail(12, bytes.clone(), &file.mime_type)
        else {
            panic!()
        };
        assert!(Arc::ptr_eq(&bytes, &clip.bytes));
        cache.retain(&HashSet::new());
        assert!(cache.get(key, &file).is_none());
        for message_id in 0..30 {
            cache.insert(
                pb::MessageKey { message_id, ..key },
                file.clone(),
                vec![1; 1024],
            );
        }
        assert_eq!(cache.0.len(), 24);
        cache.insert(key, file, vec![0; MAX as usize]);
        assert_eq!(cache.0.len(), 1);
    }
    #[test]
    fn preview_rejects_arbitrary_content() {
        assert!(extension("application/x-msdownload").is_none());
        assert!(preview(b"MZ".to_vec(), "audio/mp4").is_none());
        assert!(preview(b"<script>".to_vec(), "image/jpeg").is_none());
        assert!(!matches_type("mp4", b"MZ"));
        assert!(decode(b"not an image", 384).is_none());
    }

    #[test]
    fn preview_trusts_container_within_the_voice_allowlist() {
        let mp4 = b"0000ftypM4A ";
        assert_eq!(playback_type("audio/aac", mp4), Some("audio/mp4"));
        assert_eq!(
            playback_type("audio/mp4", &[0xff, 0xf1, 0x50]),
            Some("audio/aac")
        );
        assert_eq!(playback_type("audio/opus", b"OggS"), Some("audio/ogg"));
        assert_eq!(
            playback_type("audio/mpeg", &[0xff, 0xfb]),
            Some("audio/mpeg")
        );
        assert_eq!(playback_type("audio/unknown", mp4), None);
        assert_eq!(playback_type("text/html", mp4), None);
        assert_eq!(playback_type("video/mp4", b"OggS"), None);
    }

    #[test]
    fn photos_decode_in_process_with_or_without_jpeg_conversion() {
        use image::ImageFormat::*;
        for (format, mime) in [
            (Jpeg, "image/jpeg"),
            (Png, "image/png"),
            (WebP, "image/webp"),
            (Bmp, "image/bmp"),
        ] {
            let mut image = Cursor::new(vec![]);
            DynamicImage::new_rgb8(24, 12)
                .write_to(&mut image, format)
                .unwrap();
            let bytes = image.into_inner();
            assert!(matches_type(extension(mime).unwrap(), &bytes));
            assert!(matches!(
                thumbnail(9, Arc::new(bytes.clone()), mime),
                crate::model::Event::Thumbnail(9, Some(_))
            ));
            let Some(Preview::Image(photo)) = preview(bytes, mime) else {
                panic!()
            };
            assert_eq!((photo.width, photo.height), (24, 12));
        }
    }
}
