//! Validate declarations and require the same purpose and owner on every publication and read.

use ripple_wire::rl::{
    self, download_chunk_request::Source, message_body::Content, request::Payload as Request,
    response::Payload as Response, ErrorCode,
};
use std::{io, path::PathBuf};

use super::conversation_service::PrivateChat;
use crate::{
    common::valid_id,
    repository::{
        durable_files::DurableFiles,
        file_repository::{avatar::MAX_AVATAR_BYTES, CHUNK_BYTES, MAX_FILE_BYTES},
        mysql_messages::MysqlMessages,
    },
};

#[derive(PartialEq)]
enum MediaKind {
    Image,
    Audio,
    RoundVideo,
    Sealed,
}

fn media_kind(mime: &str, name: &str) -> Option<MediaKind> {
    match mime {
        "application/octet-stream" if name == "sealed.bin" => Some(MediaKind::Sealed),
        "image/jpeg" => Some(MediaKind::Image),
        "audio/mp4" | "audio/mpeg" | "audio/aac" | "audio/ogg" | "audio/wav" | "audio/flac"
        | "audio/webm" | "audio/3gpp" | "audio/opus" => Some(MediaKind::Audio),
        // In v1 only this exact FileInfo convention describes a round video.
        "video/mp4" if name == "round.mp4" => Some(MediaKind::RoundVideo),
        _ => None,
    }
}

pub(super) struct FileService(DurableFiles);

impl FileService {
    pub(super) fn mysql(pool: mysql::Pool, directory: PathBuf) -> io::Result<Self> {
        DurableFiles::new(pool, directory).map(Self)
    }

    pub(super) fn upload(&self, owner: i32, request: Request) -> Result<Response, ErrorCode> {
        if let Request::BeginUpload(input) = &request {
            Self::validate_declaration(input)?;
        }
        self.0.upload(owner, request)
    }

    fn validate_declaration(input: &rl::BeginUploadRequest) -> Result<(), ErrorCode> {
        if !valid_id(&input.operation_id)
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
        let limit = match input.purpose() {
            rl::FilePurpose::Chat => MAX_FILE_BYTES,
            rl::FilePurpose::UserAvatar if input.mime_type == "image/jpeg" => MAX_AVATAR_BYTES,
            _ => return Err(ErrorCode::InvalidArgument),
        };
        if input.size_bytes > limit {
            return Err(ErrorCode::FileTooLarge);
        }

        Ok(())
    }

    fn completed(
        &self,
        owner: i32,
        file_id: &[u8],
        purpose: rl::FilePurpose,
    ) -> Result<rl::FileInfo, ErrorCode> {
        let (actual_owner, actual_purpose, stored) = self.0.metadata(file_id)?;
        if owner != actual_owner || purpose != actual_purpose {
            return Err(ErrorCode::PermissionDenied);
        }
        Ok(stored)
    }

    pub(super) fn avatar(
        &self,
        tx: &mut mysql::Transaction<'_>,
        owner: i32,
        file_id: &[u8],
    ) -> Result<rl::FileInfo, ErrorCode> {
        let (_, actual_owner, purpose, file) = self.0.published_in(tx, file_id)?;
        if owner != actual_owner || purpose != rl::FilePurpose::UserAvatar {
            return Err(ErrorCode::PermissionDenied);
        }
        Ok(file)
    }

    fn validate_file(
        &self,
        sender: i32,
        info: Option<&rl::FileInfo>,
        expected: MediaKind,
    ) -> Result<(), ErrorCode> {
        let info = info.ok_or(ErrorCode::InvalidArgument)?;
        let stored = self.completed(sender, &info.file_id, rl::FilePurpose::Chat)?;
        // Never accept substituted metadata or a different type for an existing file.
        if &stored != info || media_kind(&info.mime_type, &info.name) != Some(expected) {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }

    pub(super) fn validate_sealed(&self, sender: i32, id: &[u8]) -> Result<(), ErrorCode> {
        if !valid_id(id) {
            return Err(ErrorCode::InvalidArgument);
        }
        let file = self.completed(sender, id, rl::FilePurpose::Chat)?;
        if media_kind(&file.mime_type, &file.name) != Some(MediaKind::Sealed) {
            return Err(ErrorCode::InvalidArgument);
        }
        Ok(())
    }

    // Hold the publication lock through queue admission so reclamation cannot
    // invalidate a completed attachment between validation and reservation.
    pub(super) fn reserve_sealed(
        &self,
        tx: &mut mysql::Transaction<'_>,
        sender: i32,
        id: &[u8],
    ) -> Result<(), ErrorCode> {
        let (_, owner, purpose, file) = self.0.published_in(tx, id)?;
        if owner != sender || purpose != rl::FilePurpose::Chat {
            return Err(ErrorCode::PermissionDenied);
        }
        if media_kind(&file.mime_type, &file.name) != Some(MediaKind::Sealed) {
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
        messages: &MysqlMessages,
        chat: &PrivateChat,
        viewer: i32,
        input: rl::DownloadChunkRequest,
    ) -> Result<Response, ErrorCode> {
        let Some(Source::Message(key)) = input.source else {
            return Err(ErrorCode::PermissionDenied);
        };
        if !chat.can_read(viewer, key.conversation_id) || key.message_id <= 0 {
            return Err(ErrorCode::PermissionDenied);
        }
        // Authorize each chunk from that exact message, never from the uploaded file ID alone.
        let (state, body) = messages.get(viewer, key.message_id)?;
        if let Some(Content::Sealed(message)) = body.content.as_ref() {
            if chat.members.contains(&super::bot::ID) || message.file_id != input.file_id {
                return Err(ErrorCode::PermissionDenied);
            }
            self.validate_sealed(state.author, &message.file_id)?;
            return self
                .read_chunk(input, state.author, rl::FilePurpose::Chat)
                .map(Response::DownloadChunk);
        }
        // Echoes reference the human participant's own upload. Keep all message and purpose checks.
        let owner = if state.author == super::bot::ID && chat.members.contains(&super::bot::ID) {
            viewer
        } else {
            state.author
        };
        self.download_message(input, owner, &body)
    }

    pub(super) fn download_message(
        &self,
        input: rl::DownloadChunkRequest,
        owner: i32,
        body: &rl::MessageBody,
    ) -> Result<Response, ErrorCode> {
        let matches_file = |file: &rl::FileInfo| file.file_id == input.file_id;
        let referenced = match body.content.as_ref() {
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
        self.read_chunk(input, owner, rl::FilePurpose::Chat)
            .map(Response::DownloadChunk)
    }

    // The caller must authorize the exact current profile reference, not just the user ID.
    pub(super) fn download_avatar(
        &self,
        input: rl::DownloadChunkRequest,
    ) -> Result<rl::DownloadChunkResponse, ErrorCode> {
        let Some(Source::UserId(owner)) = input.source else {
            return Err(ErrorCode::PermissionDenied);
        };
        self.read_chunk(input, owner, rl::FilePurpose::UserAvatar)
    }

    fn read_chunk(
        &self,
        input: rl::DownloadChunkRequest,
        owner: i32,
        purpose: rl::FilePurpose,
    ) -> Result<rl::DownloadChunkResponse, ErrorCode> {
        if input.length == 0 || input.length as u64 > CHUNK_BYTES {
            return Err(ErrorCode::InvalidArgument);
        }
        self.0.download(input, owner, purpose)
    }
}
