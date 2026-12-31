//! MySQL owns progress and publication. The local object never changes paths.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use aws_lc_rs::digest;
use mysql::{prelude::Queryable, Pool, PooledConn, TxOpts};
use ripple_wire::rl::{
    self, request::Payload as Request, response::Payload as Response, ErrorCode,
};
use rl_runtime::Wire;
use uuid::Uuid;

use super::{
    database::{connection, unavailable},
    file_repository::{
        avatar, identifier, CHUNK_BYTES, INCOMPLETE_IDLE_LIMIT, MAX_PENDING_PER_ACCOUNT,
        MAX_RECORDS_PER_ACCOUNT, MAX_TOTAL_BYTES,
    },
};
use crate::common::clock::unix_millis;

pub(crate) struct DurableFiles {
    pool: Pool,
    root: PathBuf,
    _directory_lock: File,
    // One server owns this directory. Serialize quota checks and reservations.
    reservations: Mutex<()>,
}

fn cutoff() -> i64 {
    unix_millis() - INCOMPLETE_IDLE_LIMIT.as_millis() as i64
}

fn storage_error(_: io::Error) -> ErrorCode {
    ErrorCode::Unavailable
}

fn declaration(bytes: &[u8]) -> Result<rl::BeginUploadRequest, ErrorCode> {
    rl::BeginUploadRequest::decode(bytes).map_err(|_| ErrorCode::Internal)
}

fn info(input: rl::BeginUploadRequest, file_id: Vec<u8>) -> rl::FileInfo {
    rl::FileInfo {
        file_id,
        name: input.name,
        mime_type: input.mime_type,
        size_bytes: input.size_bytes,
        sha256: input.sha256,
    }
}

impl DurableFiles {
    pub(crate) fn new(pool: Pool, root: PathBuf) -> io::Result<Self> {
        let mut directory = fs::DirBuilder::new();
        directory.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            directory.mode(0o700);
        }
        directory.create(&root)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join(".ripple.lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Cannot exclusively lock the attachment directory"))?;
        let files = Self {
            pool,
            root,
            _directory_lock: lock,
            reservations: Mutex::new(()),
        };
        files
            .check_objects()
            .map_err(|_| io::Error::other("Check the attachment database and object directory"))?;
        Ok(files)
    }

    fn path(&self, id: Uuid) -> PathBuf {
        self.root.join(id.simple().to_string())
    }

    fn check_objects(&self) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        let objects: Vec<(Vec<u8>, u64)> = conn
            .query("SELECT upload_id, size_bytes FROM ripple_files WHERE file_id IS NOT NULL")
            .map_err(unavailable)?;
        for (id, size) in objects {
            check_length(&self.path(identifier(&id)?), size)?;
        }
        self.reclaim(&mut conn)
    }

    // Commit the tombstone before unlinking. A crash at any later step leaves a
    // retryable cleanup record, never a published row without its object.
    fn reclaim(&self, conn: &mut PooledConn) -> Result<(), ErrorCode> {
        // A first message locks the same row and clears the lease before commit. Once
        // referenced, even a later deletion or redaction must not make this file transient.
        conn.exec_drop(
            "UPDATE ripple_files SET operation_id=NULL, file_id=NULL, unclaimed_since_ms=NULL
             WHERE unclaimed_since_ms <= ? AND NOT EXISTS
             (SELECT 1 FROM ripple_send_queue q WHERE q.file_id=ripple_files.file_id)",
            (cutoff(),),
        )
        .map_err(unavailable)?;
        conn.exec_drop(
            "UPDATE ripple_files SET operation_id = NULL
             WHERE file_id IS NULL AND last_activity_ms <= ? AND operation_id IS NOT NULL",
            (cutoff(),),
        )
        .map_err(unavailable)?;
        let ids: Vec<Vec<u8>> = conn
            .query(
                "SELECT upload_id FROM ripple_files WHERE file_id IS NULL AND operation_id IS NULL",
            )
            .map_err(unavailable)?;
        for id in ids {
            self.discard(conn, identifier(&id)?)?;
        }
        Ok(())
    }

    // FileService checks the immutable declaration before append. Recheck the live
    // handle inside the message transaction to close the race with a concurrent sweep.
    pub(crate) fn claim_sealed(
        tx: &mut impl Queryable,
        owner: i32,
        file_id: &[u8],
    ) -> Result<(), ErrorCode> {
        let (actual_owner, lease): (i32, Option<i64>) = tx
            .exec_first(
                "SELECT user_id,unclaimed_since_ms FROM ripple_files WHERE file_id=? FOR UPDATE",
                (file_id,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::NotFound)?;
        if actual_owner != owner {
            return Err(ErrorCode::PermissionDenied);
        }
        if lease.is_some() {
            tx.exec_drop(
                "UPDATE ripple_files SET unclaimed_since_ms=NULL WHERE file_id=?",
                (file_id,),
            )
            .map_err(unavailable)?;
        }
        Ok(())
    }

    fn discard(&self, conn: &mut PooledConn, id: Uuid) -> Result<(), ErrorCode> {
        match fs::remove_file(self.path(id)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(ErrorCode::Unavailable),
        }
        #[cfg(unix)]
        File::open(&self.root)
            .and_then(|dir| dir.sync_all())
            .map_err(storage_error)?;
        conn.exec_drop(
            "DELETE FROM ripple_files WHERE upload_id = ? AND operation_id IS NULL",
            (id.as_bytes().as_slice(),),
        )
        .map_err(unavailable)
    }

    fn begin(&self, owner: i32, input: &rl::BeginUploadRequest) -> Result<Response, ErrorCode> {
        let _guard = self.reservations.lock().map_err(|_| ErrorCode::Internal)?;
        let mut conn = connection(&self.pool)?;
        self.reclaim(&mut conn)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let prior: Option<(Vec<u8>, Vec<u8>, u64)> = tx
            .exec_first(
                "SELECT upload_id, declaration, next_offset FROM ripple_files
                 WHERE user_id = ? AND operation_id = ? FOR UPDATE",
                (owner, &input.operation_id),
            )
            .map_err(unavailable)?;
        let (upload_id, next_offset) = if let Some((id, encoded, offset)) = prior {
            if declaration(&encoded)? != *input {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            tx.exec_drop(
                "UPDATE ripple_files SET last_activity_ms = ?,
                 unclaimed_since_ms=IF(unclaimed_since_ms IS NULL,NULL,last_activity_ms) WHERE upload_id = ?",
                (unix_millis(), &id),
            )
            .map_err(unavailable)?;
            (id, offset)
        } else {
            let (reserved, records, pending): (u64, u64, u64) = tx
                .exec_first(
                    "SELECT CAST(COALESCE(SUM(size_bytes), 0) AS UNSIGNED),
                            COUNT(CASE WHEN user_id = ? THEN 1 END),
                            COUNT(CASE WHEN user_id = ? AND (file_id IS NULL OR unclaimed_since_ms IS NOT NULL) THEN 1 END)
                     FROM ripple_files",
                    (owner, owner),
                )
                .map_err(unavailable)?
                .ok_or(ErrorCode::Internal)?;
            if records >= MAX_RECORDS_PER_ACCOUNT as u64
                || pending >= MAX_PENDING_PER_ACCOUNT as u64
                || reserved.saturating_add(input.size_bytes) > MAX_TOTAL_BYTES
            {
                return Err(ErrorCode::Unavailable);
            }
            let id = Uuid::new_v4().as_bytes().to_vec();
            tx.exec_drop(
                "INSERT INTO ripple_files
                    (upload_id, user_id, operation_id, declaration, size_bytes, last_activity_ms)
                 VALUES (?, ?, ?, ?, ?, ?)",
                (
                    &id,
                    owner,
                    &input.operation_id,
                    input.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
                    input.size_bytes,
                    unix_millis(),
                ),
            )
            .map_err(unavailable)?;
            (id, 0)
        };
        tx.commit().map_err(unavailable)?;
        Ok(Response::BeginUpload(rl::BeginUploadResponse {
            upload_id,
            chunk_bytes: CHUNK_BYTES as u32,
            next_offset,
        }))
    }

    pub(crate) fn upload(&self, owner: i32, request: Request) -> Result<Response, ErrorCode> {
        let id = match &request {
            Request::BeginUpload(input) => return self.begin(owner, input),
            Request::UploadChunk(input) => identifier(&input.upload_id)?,
            Request::GetUpload(input) => identifier(&input.upload_id)?,
            Request::FinishUpload(input) => identifier(&input.upload_id)?,
            Request::CancelUpload(input) => identifier(&input.upload_id)?,
            _ => return Err(ErrorCode::UnsupportedMethod),
        };
        let key = id.as_bytes().as_slice();
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let (encoded, offset, published): (Vec<u8>, u64, Option<Vec<u8>>) = tx
            .exec_first(
                "SELECT declaration, next_offset, file_id FROM ripple_files
                 WHERE upload_id = ? AND user_id = ? AND operation_id IS NOT NULL
                 AND (file_id IS NOT NULL OR last_activity_ms > ?) FOR UPDATE",
                (key, owner, cutoff()),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::NotFound)?;
        let input = declaration(&encoded)?;
        let sealed = input.purpose() == rl::FilePurpose::Chat
            && input.mime_type == "application/octet-stream"
            && input.name == "sealed.bin";
        if sealed
            && published.is_some()
            && matches!(request, Request::GetUpload(_) | Request::FinishUpload(_))
        {
            tx.exec_drop(
                "UPDATE ripple_files SET unclaimed_since_ms=? WHERE upload_id=? AND unclaimed_since_ms IS NOT NULL",
                (unix_millis(), key),
            ).map_err(unavailable)?;
        }
        let response = match request {
            Request::UploadChunk(chunk) => {
                let next_offset = append(&self.path(id), input.size_bytes, offset, &chunk)?;
                tx.exec_drop(
                    "UPDATE ripple_files SET next_offset = ?, last_activity_ms = ? WHERE upload_id = ?",
                    (next_offset, unix_millis(), key),
                )
                .map_err(unavailable)?;
                Response::UploadChunk(rl::UploadChunkResponse { next_offset })
            }
            Request::GetUpload(_) => Response::GetUpload(rl::GetUploadResponse {
                next_offset: offset,
                completed: published.map(|file_id| info(input, file_id)),
            }),
            Request::FinishUpload(_) => {
                let file_id = if let Some(file_id) = published {
                    file_id
                } else {
                    if offset != input.size_bytes {
                        return Err(ErrorCode::ChunkOffset);
                    }
                    verify(&self.path(id), &input)?;
                    let file_id = Uuid::new_v4().as_bytes().to_vec();
                    tx.exec_drop(
                        "UPDATE ripple_files SET file_id = ?, unclaimed_since_ms=? WHERE upload_id = ?",
                        (&file_id, sealed.then(unix_millis), key),
                    )
                    .map_err(unavailable)?;
                    file_id
                };
                Response::FinishUpload(rl::FinishUploadResponse {
                    file: Some(info(input, file_id)),
                })
            }
            Request::CancelUpload(_) => {
                if published.is_some() {
                    return Err(ErrorCode::Conflict);
                }
                tx.exec_drop(
                    "UPDATE ripple_files SET operation_id = NULL WHERE upload_id = ?",
                    (key,),
                )
                .map_err(unavailable)?;
                tx.commit().map_err(unavailable)?;
                // A failed cleanup is retried before accepting more reservations.
                let _ = self.discard(&mut conn, id);
                return Ok(Response::CancelUpload(rl::CancelUploadResponse {}));
            }
            _ => return Err(ErrorCode::UnsupportedMethod),
        };
        tx.commit().map_err(unavailable)?;
        Ok(response)
    }

    fn published(
        &self,
        file_id: &[u8],
    ) -> Result<(PathBuf, i32, rl::FilePurpose, rl::FileInfo), ErrorCode> {
        self.published_in(&mut connection(&self.pool)?, file_id)
    }

    // A profile edit already has a connection. Taking a second one here can exhaust the pool.
    pub(crate) fn published_in(
        &self,
        conn: &mut impl Queryable,
        file_id: &[u8],
    ) -> Result<(PathBuf, i32, rl::FilePurpose, rl::FileInfo), ErrorCode> {
        identifier(file_id)?;
        let (id, owner, encoded): (Vec<u8>, i32, Vec<u8>) = conn
            .exec_first(
                "SELECT upload_id, user_id, declaration FROM ripple_files WHERE file_id = ? FOR SHARE",
                (file_id,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::NotFound)?;
        let path = self.path(identifier(&id)?);
        let input = declaration(&encoded)?;
        let purpose = input.purpose();
        let file = info(input, file_id.to_vec());
        check_length(&path, file.size_bytes)?;
        Ok((path, owner, purpose, file))
    }

    pub(crate) fn metadata(
        &self,
        file_id: &[u8],
    ) -> Result<(i32, rl::FilePurpose, rl::FileInfo), ErrorCode> {
        let (_, owner, purpose, file) = self.published(file_id)?;
        Ok((owner, purpose, file))
    }

    pub(crate) fn download(
        &self,
        input: rl::DownloadChunkRequest,
        owner: i32,
        purpose: rl::FilePurpose,
    ) -> Result<rl::DownloadChunkResponse, ErrorCode> {
        let (path, actual_owner, actual_purpose, file) = self.published(&input.file_id)?;
        if owner != actual_owner || purpose != actual_purpose {
            return Err(ErrorCode::PermissionDenied);
        }
        if !(1..=CHUNK_BYTES).contains(&u64::from(input.length)) {
            return Err(ErrorCode::InvalidArgument);
        }
        if input.offset > file.size_bytes {
            return Err(ErrorCode::ChunkOffset);
        }
        let remaining = file.size_bytes - input.offset;
        let length = remaining.min(u64::from(input.length));
        Ok(rl::DownloadChunkResponse {
            offset: input.offset,
            data: read_bytes(&path, input.offset, length as usize)?,
            eof: length == remaining,
        })
    }
}

fn check_length(path: &Path, expected: u64) -> Result<(), ErrorCode> {
    let metadata = path.symlink_metadata().map_err(storage_error)?;
    if !metadata.is_file() || metadata.len() != expected {
        return Err(ErrorCode::Unavailable);
    }
    Ok(())
}

fn read_bytes(path: &Path, offset: u64, size: usize) -> Result<Vec<u8>, ErrorCode> {
    let mut file = File::open(path).map_err(storage_error)?;
    file.seek(SeekFrom::Start(offset)).map_err(storage_error)?;
    let mut data = vec![0; size];
    file.read_exact(&mut data).map_err(storage_error)?;
    Ok(data)
}

fn append(
    path: &Path,
    size: u64,
    confirmed: u64,
    chunk: &rl::UploadChunkRequest,
) -> Result<u64, ErrorCode> {
    if chunk.offset >= size
        || chunk.offset > confirmed
        || !chunk.offset.is_multiple_of(CHUNK_BYTES)
        || chunk.data.len() as u64 != CHUNK_BYTES.min(size - chunk.offset)
    {
        return Err(ErrorCode::ChunkOffset);
    }
    if chunk.offset < confirmed {
        if read_bytes(path, chunk.offset, chunk.data.len())? != chunk.data {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        return Ok(confirmed);
    }

    // A crash before the SQL commit can leave an unconfirmed tail. Never
    // truncate or overwrite the committed prefix, even on a partial write.
    let mut options = OpenOptions::new();
    options.write(true);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() >= confirmed => {}
        Err(error) if confirmed == 0 && error.kind() == io::ErrorKind::NotFound => {
            options.create_new(true);
        }
        _ => return Err(ErrorCode::Unavailable),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(storage_error)?;
    file.seek(SeekFrom::Start(confirmed))
        .map_err(storage_error)?;
    file.write_all(&chunk.data).map_err(storage_error)?;
    let next = confirmed + chunk.data.len() as u64;
    file.set_len(next).map_err(storage_error)?;
    file.sync_all().map_err(storage_error)?;
    #[cfg(unix)]
    if confirmed == 0 {
        let root = path.parent().ok_or(ErrorCode::Internal)?;
        File::open(root)
            .and_then(|dir| dir.sync_all())
            .map_err(storage_error)?;
    }
    Ok(next)
}

fn verify(path: &Path, input: &rl::BeginUploadRequest) -> Result<(), ErrorCode> {
    check_length(path, input.size_bytes)?;
    if input.purpose() == rl::FilePurpose::UserAvatar {
        if input.size_bytes > avatar::MAX_AVATAR_BYTES {
            return Err(ErrorCode::FileTooLarge);
        }
        let bytes = read_bytes(path, 0, input.size_bytes as usize)?;
        if digest::digest(&digest::SHA256, &bytes).as_ref() != input.sha256 {
            return Err(ErrorCode::DigestMismatch);
        }
        return avatar::validate(&bytes);
    }
    let mut file = File::open(path)
        .map_err(storage_error)?
        .take(input.size_bytes);
    let mut context = digest::Context::new(&digest::SHA256);
    let mut buffer = [0; CHUNK_BYTES as usize];
    while file.limit() > 0 {
        let length = file.limit().min(CHUNK_BYTES) as usize;
        file.read_exact(&mut buffer[..length])
            .map_err(storage_error)?;
        context.update(&buffer[..length]);
    }
    if context.finish().as_ref() != input.sha256 {
        return Err(ErrorCode::DigestMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object() -> PathBuf {
        std::env::temp_dir().join(format!("ripple-upload-{}", Uuid::new_v4()))
    }

    fn chunk(offset: u64, data: Vec<u8>) -> rl::UploadChunkRequest {
        rl::UploadChunkRequest {
            upload_id: Vec::new(),
            offset,
            data,
        }
    }

    #[test]
    fn retry_after_disk_write_before_commit_preserves_the_confirmed_prefix() {
        let path = object();
        let size = CHUNK_BYTES + 3;
        let first = chunk(0, vec![17; CHUNK_BYTES as usize]);
        assert_eq!(append(&path, size, 0, &first), Ok(CHUNK_BYTES));
        // The first final chunk reached disk, but its SQL transaction rolled back.
        let lost = chunk(CHUNK_BYTES, vec![1, 2, 3]);
        assert_eq!(append(&path, size, CHUNK_BYTES, &lost), Ok(size));
        let final_chunk = chunk(CHUNK_BYTES, vec![4, 5, 6]);
        assert_eq!(append(&path, size, CHUNK_BYTES, &final_chunk), Ok(size));
        assert_eq!(append(&path, size, size, &first), Ok(size));
        assert_eq!(append(&path, size, size, &final_chunk), Ok(size));
        assert_eq!(
            append(&path, size, size, &lost),
            Err(ErrorCode::IdempotencyMismatch)
        );
        let mut expected = first.data;
        expected.extend_from_slice(&final_chunk.data);
        let mut input = rl::BeginUploadRequest {
            size_bytes: size,
            sha256: digest::digest(&digest::SHA256, &expected).as_ref().to_vec(),
            ..Default::default()
        };
        assert_eq!(verify(&path, &input), Ok(()));
        input.sha256[0] ^= 1;
        assert_eq!(verify(&path, &input), Err(ErrorCode::DigestMismatch));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_or_truncated_confirmed_bytes_cannot_be_filled_with_zeroes() {
        let path = object();
        let size = CHUNK_BYTES + 1;
        let last = chunk(CHUNK_BYTES, vec![2]);
        assert_eq!(append(&path, size, 0, &last), Err(ErrorCode::ChunkOffset));
        assert_eq!(
            append(&path, size, CHUNK_BYTES, &last),
            Err(ErrorCode::Unavailable)
        );
        assert!(!path.exists());
        fs::write(&path, [1]).unwrap();
        assert_eq!(
            append(&path, size, CHUNK_BYTES, &last),
            Err(ErrorCode::Unavailable)
        );
        assert_eq!(check_length(&path, size), Err(ErrorCode::Unavailable));
        assert_eq!(fs::read(&path).unwrap(), [1]);
        fs::remove_file(path).unwrap();
    }
}
