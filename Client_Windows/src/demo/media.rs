use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::Path,
};

use aws_lc_rs::digest;
use ripple_wire::pb::{download_chunk_request::Source, message_body::Content};
use tokio::io::AsyncWrite;

use super::{pb, unexpected, Client, Method, Request, Response, CHAT_ID};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const CHUNK_BYTES: u64 = 65_536;

pub(super) fn describe(content: Content) -> io::Result<(pb::FileInfo, String)> {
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
            (Some(file), "Round video".to_owned())
        }
        _ => return Err(unexpected()),
    };
    let file = file.ok_or_else(unexpected)?;
    if file.file_id.len() != 16
        || !(1..=MAX_FILE_BYTES).contains(&file.size_bytes)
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
fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut output = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(error) = output.write_all(data).and_then(|_| output.flush()) {
        drop(output);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

impl<W: AsyncWrite + Unpin> Client<W> {
    pub(super) async fn save(&mut self, args: &str) -> io::Result<()> {
        let Some((id, path)) = args
            .split_once(' ')
            .and_then(|(id, path)| {
                Some((id.trim_start_matches('#').parse::<i64>().ok()?, path.trim()))
            })
            .filter(|(_, path)| !path.is_empty())
        else {
            self.chat
                .inform("Usage: /save <message-id> <new-file-path>");
            return Ok(());
        };
        let Some(file) = self
            .chat
            .entries
            .get(&id)
            .and_then(|entry| entry.file.clone())
        else {
            self.chat.inform("No attachment with that message ID.");
            return Ok(());
        };
        let key = pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: id,
        };
        if let Some(bytes) = self.download(&file, Source::Message(key)).await? {
            if self.chat.entries.contains_key(&id) {
                self.write_download(path, bytes, &format!("attachment #{id}"))
                    .await?;
            }
        }
        Ok(())
    }

    pub(super) async fn photo(&mut self, arg: &str) -> io::Result<()> {
        let Some((who, path)) = arg
            .split_once(' ')
            .filter(|(who, _)| matches!(*who, "me" | "peer"))
        else {
            self.chat.inform("/photo me|peer PATH");
            return Ok(());
        };
        self.refresh_profiles().await?;
        let index = if who == "me" {
            self.chat.me
        } else {
            1 - self.chat.me
        };
        let profile = &self.chat.profiles[index];
        let Some(file) = profile.avatar.clone() else {
            self.chat.inform("暂未设置头像");
            return Ok(());
        };
        if let Some(bytes) = self
            .download(&file, Source::UserId(profile.user_id))
            .await?
        {
            self.write_download(path, bytes, "avatar").await?;
        }
        Ok(())
    }

    async fn write_download(&mut self, path: &str, bytes: Vec<u8>, label: &str) -> io::Result<()> {
        let path = path.trim().trim_matches('"').to_owned();
        let length = bytes.len();
        match tokio::task::spawn_blocking(move || write_new(Path::new(&path), &bytes)).await? {
            Ok(()) => self.chat.inform(format!("Saved {label} ({length} bytes).")),
            Err(error) => self
                .chat
                .inform(format!("Could not create the new file: {error}")),
        }
        Ok(())
    }

    pub(super) async fn download(
        &mut self,
        file: &pb::FileInfo,
        source: Source,
    ) -> io::Result<Option<Vec<u8>>> {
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
            let chunk = match self
                .call(Method::DownloadChunk, Request::DownloadChunk(request))
                .await?
            {
                Response::DownloadChunk(chunk) => chunk,
                Response::Error(error) => {
                    self.chat.inform(format!(
                        "Could not download attachment: {}",
                        error.code().as_str_name()
                    ));
                    return Ok(None);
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
            self.chat
                .inform("The attachment failed SHA-256 verification. No file was created.");
            return Ok(None);
        }
        Ok(Some(bytes))
    }
}
