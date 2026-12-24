//! Owner-scoped uploads, resumable offsets and immutable file handles.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use ripple_wire::pb::{self, response::Payload as Response, ErrorCode};
use uuid::Uuid;

use crate::{common::valid_id, storage::file_storage::FileStorage};

pub(crate) mod avatar;

pub(crate) const CHUNK_BYTES: u64 = 65_536;
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const MAX_PENDING_PER_ACCOUNT: usize = 4;
pub(crate) const MAX_RECORDS_PER_ACCOUNT: usize = 4096;
pub(crate) const INCOMPLETE_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub(crate) struct FileRepository {
    uploads: HashMap<Uuid, Upload>,
    // Link a published file ID to its original buffer, without a second copy of the data.
    files: HashMap<Uuid, Uuid>,
}

struct Upload {
    owner: i32,
    declaration: pb::BeginUploadRequest,
    data: FileStorage,
    completed: Option<pb::FileInfo>,
    updated: Instant,
}

pub(crate) fn identifier(bytes: &[u8]) -> Result<Uuid, ErrorCode> {
    if !valid_id(bytes) {
        return Err(ErrorCode::InvalidArgument);
    }
    Uuid::from_slice(bytes).map_err(|_| ErrorCode::InvalidArgument)
}

pub(crate) struct PublishedFile<'a> {
    pub(crate) owner: i32,
    pub(crate) purpose: pb::FilePurpose,
    pub(crate) info: &'a pb::FileInfo,
    pub(crate) data: &'a [u8],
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

impl FileRepository {
    pub(crate) fn reserve_upload(
        &mut self,
        owner: i32,
        input: pb::BeginUploadRequest,
    ) -> Result<Response, ErrorCode> {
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
        let upload = Upload {
            owner,
            data: FileStorage::reserve(input.size_bytes)?,
            declaration: input,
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

    pub(crate) fn append(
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
        upload.data.append(input.offset as usize, &input.data)?;
        upload.updated = Instant::now();
        Ok(Response::UploadChunk(pb::UploadChunkResponse {
            next_offset: upload.data.len() as u64,
        }))
    }

    pub(crate) fn progress(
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

    pub(crate) fn finish(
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
        if !upload.data.matches_digest(&declaration.sha256) {
            return Err(ErrorCode::DigestMismatch);
        }
        if declaration.purpose() == pb::FilePurpose::UserAvatar {
            avatar::validate(upload.data.bytes())?;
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

    pub(crate) fn cancel(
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

    pub(crate) fn completed(&self, file_id: &[u8]) -> Result<PublishedFile<'_>, ErrorCode> {
        let upload = self.file(file_id)?;
        Ok(PublishedFile {
            owner: upload.owner,
            purpose: upload.declaration.purpose(),
            info: upload.completed.as_ref().ok_or(ErrorCode::NotFound)?,
            data: upload.data.bytes(),
        })
    }
}
