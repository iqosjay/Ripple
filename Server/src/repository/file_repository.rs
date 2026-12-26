//! Owner-scoped uploads, resumable offsets and immutable file handles.

use std::time::Duration;

use ripple_wire::pb::ErrorCode;
use uuid::Uuid;

use crate::common::valid_id;

pub(crate) mod avatar;

pub(crate) const CHUNK_BYTES: u64 = 65_536;
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const MAX_PENDING_PER_ACCOUNT: usize = 4;
pub(crate) const MAX_RECORDS_PER_ACCOUNT: usize = 4096;
pub(crate) const INCOMPLETE_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

pub(crate) fn identifier(bytes: &[u8]) -> Result<Uuid, ErrorCode> {
    if !valid_id(bytes) {
        return Err(ErrorCode::InvalidArgument);
    }
    Uuid::from_slice(bytes).map_err(|_| ErrorCode::InvalidArgument)
}
