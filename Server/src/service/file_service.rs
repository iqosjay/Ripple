//! Validate file declarations and enforce access through the exact source message.

use ripple_wire::pb::{
    self, download_chunk_request::Source, message_body::Content, request::Payload as Request,
    response::Payload as Response, ErrorCode,
};
use std::{io, path::PathBuf, sync::RwLock};

use super::conversation_service::PrivateChat;
use crate::{
    common::valid_id,
    repository::{
        durable_files::DurableFiles,
        file_repository::{FileRepository, CHUNK_BYTES, MAX_FILE_BYTES},
        message_repository::MessageRepository,
    },
};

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
        // In v1 only this exact FileInfo convention describes a round video.
        "video/mp4" if name == "round.mp4" => Some(MediaKind::RoundVideo),
        _ => None,
    }
}

pub(super) enum FileService {
    Memory(RwLock<FileRepository>),
    Mysql(DurableFiles),
}

impl Default for FileService {
    fn default() -> Self {
        Self::Memory(RwLock::default())
    }
}

impl FileService {
    pub(super) fn mysql(pool: mysql::Pool, directory: PathBuf) -> io::Result<Self> {
        DurableFiles::new(pool, directory).map(Self::Mysql)
    }

    pub(super) fn upload(&self, owner: i32, request: Request) -> Result<Response, ErrorCode> {
        if let Request::BeginUpload(input) = &request {
            Self::validate_declaration(input)?;
        }
        let mut files = match self {
            Self::Mysql(store) => return store.upload(owner, request),
            Self::Memory(repository) => repository.write().map_err(|_| ErrorCode::Internal)?,
        };
        match request {
            Request::BeginUpload(input) => files.reserve_upload(owner, input),
            Request::UploadChunk(input) => files.append(owner, input),
            Request::GetUpload(input) => files.progress(owner, input),
            Request::FinishUpload(input) => files.finish(owner, input),
            Request::CancelUpload(input) => files.cancel(owner, input),
            _ => Err(ErrorCode::UnsupportedMethod),
        }
    }

    fn validate_declaration(input: &pb::BeginUploadRequest) -> Result<(), ErrorCode> {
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

        Ok(())
    }

    fn validate_file(
        &self,
        sender: i32,
        info: Option<&pb::FileInfo>,
        expected: MediaKind,
    ) -> Result<(), ErrorCode> {
        let info = info.ok_or(ErrorCode::InvalidArgument)?;
        let (owner, stored) = match self {
            Self::Mysql(store) => store.metadata(&info.file_id)?,
            Self::Memory(repository) => {
                let files = repository.read().map_err(|_| ErrorCode::Internal)?;
                let upload = files.completed(&info.file_id)?;
                (upload.owner, upload.info.clone())
            }
        };
        if owner != sender {
            return Err(ErrorCode::PermissionDenied);
        }
        // Never accept substituted metadata or a different type for an existing file.
        if &stored != info || media_kind(&info.mime_type, &info.name) != Some(expected) {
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

    pub(super) fn download(
        &self,
        messages: &MessageRepository,
        chat: &PrivateChat,
        viewer: i32,
        input: pb::DownloadChunkRequest,
    ) -> Result<Response, ErrorCode> {
        let Some(Source::Message(key)) = input.source else {
            return Err(ErrorCode::PermissionDenied);
        };
        if !chat.can_read(viewer, key.conversation_id) || key.message_id <= 0 {
            return Err(ErrorCode::PermissionDenied);
        }
        // Authorize each chunk from that exact message, never from the uploaded file ID alone.
        let index = usize::try_from(key.message_id - 1).map_err(|_| ErrorCode::NotFound)?;
        let message = messages.get(viewer, index)?;
        if message.key != Some(key) {
            return Err(ErrorCode::NotFound);
        }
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
        if input.length == 0 || input.length as u64 > CHUNK_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
        let files = match self {
            Self::Mysql(store) => return store.download(input),
            Self::Memory(repository) => repository.read().map_err(|_| ErrorCode::Internal)?,
        };
        let file = files.completed(&input.file_id)?;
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
