//! In-memory attachments for the fixed two-party demo. Upload handles never grant read access.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use aws_lc_rs::digest;
use ripple_wire::pb::{download_chunk_request::Source, message_body::Content};
use uuid::Uuid;

use super::{pb, valid_id, ErrorCode, Response, State, CHAT_ID, USERS};

const CHUNK_BYTES: u64 = 65_536;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PENDING_PER_ACCOUNT: usize = 4;
const MAX_RECORDS_PER_ACCOUNT: usize = 4096;
const INCOMPLETE_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub(super) struct Transfers {
    uploads: HashMap<Uuid, Upload>,
    // Link a published file ID to its original buffer, without a second copy of the data.
    files: HashMap<Uuid, Uuid>,
}

struct Upload {
    owner: i32,
    declaration: pb::BeginUploadRequest,
    data: Vec<u8>,
    digest: digest::Context,
    completed: Option<pb::FileInfo>,
    updated: Instant,
}

fn identifier(bytes: &[u8]) -> Result<Uuid, ErrorCode> {
    if !valid_id(bytes) {
        return Err(ErrorCode::InvalidArgument);
    }
    Uuid::from_slice(bytes).map_err(|_| ErrorCode::InvalidArgument)
}

#[derive(PartialEq)]
enum MediaKind {
    Image,
    Audio,
    RoundVideo,
}

fn media_kind(mime: &str, name: &str) -> Option<MediaKind> {
    match mime {
        "image/jpeg" => Some(MediaKind::Image),
        "audio/mp4" | "audio/mpeg" | "audio/aac" | "audio/ogg" | "audio/wav" | "audio/flac"
        | "audio/webm" | "audio/3gpp" | "audio/opus" => Some(MediaKind::Audio),
        // In v1 only this exact FileInfo convention is a round video in the demo.
        "video/mp4" if name == "round.mp4" => Some(MediaKind::RoundVideo),
        _ => None,
    }
}

impl Upload {
    fn expired(&self) -> bool {
        self.completed.is_none() && self.updated.elapsed() >= INCOMPLETE_IDLE_LIMIT
    }

    fn begin_reply(&self, id: Uuid) -> Response {
        Response::BeginUpload(pb::BeginUploadResponse {
            upload_id: id.as_bytes().to_vec(),
            chunk_bytes: CHUNK_BYTES as u32,
            next_offset: self.data.len() as u64,
        })
    }
}

impl Transfers {
    pub(super) fn begin(
        &mut self,
        owner: i32,
        input: pb::BeginUploadRequest,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&input.operation_id)
            || input.purpose() != pb::FilePurpose::Chat
            || input.name.len() > 255
            || matches!(input.name.trim(), "" | "." | "..")
            || input.name.contains(['/', '\\'])
            || input.name.chars().any(char::is_control)
            || media_kind(&input.mime_type, &input.name).is_none()
            || input.size_bytes == 0
            || input.sha256.len() != 32
        {
            return Err(ErrorCode::InvalidArgument);
        }
        if input.size_bytes > MAX_FILE_BYTES {
            return Err(ErrorCode::FileTooLarge);
        }

        // Reclaim abandoned partial uploads only. A published attachment survives offline periods.
        self.uploads.retain(|_, upload| !upload.expired());
        let mut reserved = 0;
        let mut records = 0;
        let mut pending = 0;
        for (&id, upload) in &mut self.uploads {
            reserved += upload.declaration.size_bytes;
            if upload.owner != owner {
                continue;
            }
            if upload.declaration.operation_id == input.operation_id {
                if upload.declaration != input {
                    return Err(ErrorCode::IdempotencyMismatch);
                }
                upload.updated = Instant::now();
                return Ok(upload.begin_reply(id));
            }
            records += 1;
            if upload.completed.is_none() {
                pending += 1;
            }
        }
        if records >= MAX_RECORDS_PER_ACCOUNT
            || pending >= MAX_PENDING_PER_ACCOUNT
            || reserved + input.size_bytes > MAX_TOTAL_BYTES
        {
            return Err(ErrorCode::Unavailable);
        }
        let id = Uuid::new_v4();
        let mut data = Vec::new();
        data.try_reserve_exact(input.size_bytes as usize)
            .map_err(|_| ErrorCode::Unavailable)?;
        let upload = Upload {
            owner,
            declaration: input,
            data,
            digest: digest::Context::new(&digest::SHA256),
            completed: None,
            updated: Instant::now(),
        };
        let reply = upload.begin_reply(id);
        self.uploads.insert(id, upload);
        Ok(reply)
    }

    fn owned(&mut self, owner: i32, id: Uuid) -> Result<&mut Upload, ErrorCode> {
        self.uploads
            .get_mut(&id)
            .filter(|upload| upload.owner == owner && !upload.expired())
            .ok_or(ErrorCode::NotFound)
    }

    pub(super) fn append(
        &mut self,
        owner: i32,
        input: pb::UploadChunkRequest,
    ) -> Result<Response, ErrorCode> {
        let upload = self.owned(owner, identifier(&input.upload_id)?)?;
        let length = upload.declaration.size_bytes;
        if input.offset >= length
            || input.offset > upload.data.len() as u64
            || !input.offset.is_multiple_of(CHUNK_BYTES)
            || input.data.len() as u64 != CHUNK_BYTES.min(length - input.offset)
        {
            return Err(ErrorCode::ChunkOffset);
        }
        let start = input.offset as usize;
        if start == upload.data.len() {
            upload.digest.update(&input.data);
            upload.data.extend_from_slice(&input.data);
        } else if upload.data.get(start..start + input.data.len()) != Some(input.data.as_slice()) {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        upload.updated = Instant::now();
        Ok(Response::UploadChunk(pb::UploadChunkResponse {
            next_offset: upload.data.len() as u64,
        }))
    }

    pub(super) fn progress(
        &mut self,
        owner: i32,
        input: pb::GetUploadRequest,
    ) -> Result<Response, ErrorCode> {
        let upload = self.owned(owner, identifier(&input.upload_id)?)?;
        Ok(Response::GetUpload(pb::GetUploadResponse {
            next_offset: upload.data.len() as u64,
            completed: upload.completed.clone(),
        }))
    }

    pub(super) fn finish(
        &mut self,
        owner: i32,
        input: pb::FinishUploadRequest,
    ) -> Result<Response, ErrorCode> {
        let id = identifier(&input.upload_id)?;
        let upload = self.owned(owner, id)?;
        if let Some(info) = &upload.completed {
            return Ok(Response::FinishUpload(pb::FinishUploadResponse {
                file: Some(info.clone()),
            }));
        }
        let declaration = &upload.declaration;
        if upload.data.len() as u64 != declaration.size_bytes {
            return Err(ErrorCode::ChunkOffset);
        }
        if upload.digest.clone().finish().as_ref() != declaration.sha256 {
            return Err(ErrorCode::DigestMismatch);
        }
        let file_id = Uuid::new_v4();
        let file = pb::FileInfo {
            file_id: file_id.as_bytes().to_vec(),
            name: declaration.name.clone(),
            mime_type: declaration.mime_type.clone(),
            size_bytes: declaration.size_bytes,
            sha256: declaration.sha256.clone(),
        };
        upload.completed = Some(file.clone());
        self.files.insert(file_id, id);
        Ok(Response::FinishUpload(pb::FinishUploadResponse {
            file: Some(file),
        }))
    }

    pub(super) fn cancel(
        &mut self,
        owner: i32,
        input: pb::CancelUploadRequest,
    ) -> Result<Response, ErrorCode> {
        let id = identifier(&input.upload_id)?;
        if self.owned(owner, id)?.completed.is_some() {
            return Err(ErrorCode::Conflict);
        }
        self.uploads.remove(&id);
        Ok(Response::CancelUpload(pb::CancelUploadResponse {}))
    }

    fn file(&self, file_id: &[u8]) -> Result<&Upload, ErrorCode> {
        self.files
            .get(&identifier(file_id)?)
            .and_then(|id| self.uploads.get(id))
            .ok_or(ErrorCode::NotFound)
    }

    fn validate_file(
        &self,
        sender: i32,
        info: Option<&pb::FileInfo>,
        expected: MediaKind,
    ) -> Result<(), ErrorCode> {
        let info = info.ok_or(ErrorCode::InvalidArgument)?;
        let upload = self.file(&info.file_id)?;
        if upload.owner != sender {
            return Err(ErrorCode::PermissionDenied);
        }
        // Never accept substituted metadata or a different type for an existing file.
        if upload.completed.as_ref() != Some(info)
            || media_kind(&info.mime_type, &info.name) != Some(expected)
        {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }

    pub(super) fn validate_media(&self, sender: i32, content: &Content) -> Result<(), ErrorCode> {
        match content {
            Content::Image(image)
                if (1..=4096).contains(&image.width) && (1..=4096).contains(&image.height) =>
            {
                self.validate_file(sender, image.image.as_ref(), MediaKind::Image)?;
                if let Some(thumbnail) = &image.thumbnail {
                    self.validate_file(sender, Some(thumbnail), MediaKind::Image)?;
                }
                Ok(())
            }
            Content::Audio(audio) if audio.duration_ms > 0 => {
                self.validate_file(sender, audio.file.as_ref(), MediaKind::Audio)
            }
            Content::File(file) => self.validate_file(sender, Some(file), MediaKind::RoundVideo),
            _ => Err(ErrorCode::InvalidArgument),
        }
    }
}

impl State {
    pub(super) fn download(
        &self,
        viewer: i32,
        input: pb::DownloadChunkRequest,
    ) -> Result<Response, ErrorCode> {
        let Some(Source::Message(key)) = input.source else {
            return Err(ErrorCode::PermissionDenied);
        };
        if key.conversation_id != CHAT_ID
            || key.message_id <= 0
            || !USERS.iter().any(|user| user.id == viewer)
        {
            return Err(ErrorCode::PermissionDenied);
        }
        // In this two-account demo every message in CHAT_ID is visible to both participants.
        // Authorize each chunk from that exact message, never from the uploaded file ID alone.
        let message = usize::try_from(key.message_id - 1)
            .ok()
            .and_then(|index| self.messages.get(index))
            .filter(|message| message.key == Some(key))
            .ok_or(ErrorCode::NotFound)?;
        let matches_file = |file: &pb::FileInfo| file.file_id == input.file_id;
        let referenced = match message.body.as_ref().and_then(|body| body.content.as_ref()) {
            Some(Content::Image(image)) => {
                image.image.as_ref().is_some_and(matches_file)
                    || image.thumbnail.as_ref().is_some_and(matches_file)
            }
            Some(Content::Audio(audio)) => audio.file.as_ref().is_some_and(matches_file),
            Some(Content::File(file)) => {
                matches_file(file)
                    && media_kind(&file.mime_type, &file.name) == Some(MediaKind::RoundVideo)
            }
            _ => false,
        };
        if !referenced {
            return Err(ErrorCode::PermissionDenied);
        }
        let file = self.transfers.file(&input.file_id)?;
        if input.length == 0 || input.length as u64 > CHUNK_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
        if input.offset > file.data.len() as u64 {
            return Err(ErrorCode::ChunkOffset);
        }
        let start = input.offset as usize;
        let end = (start + input.length as usize).min(file.data.len());
        Ok(Response::DownloadChunk(pb::DownloadChunkResponse {
            offset: input.offset,
            data: file.data[start..end].to_vec(),
            eof: end == file.data.len(),
        }))
    }
}
