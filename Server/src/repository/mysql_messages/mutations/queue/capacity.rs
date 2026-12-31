//! Admission limits apply only to new work. Replays and the drain path must
//! remain available when capacity is exhausted.
use super::{unavailable, ErrorCode, Result};
use mysql::{prelude::Queryable, Transaction};

const MAX_JOBS: u64 = 4096;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MIN_DISK_BYTES: u64 = 256 * 1024 * 1024;

#[cfg(unix)]
fn free_bytes(directory: &str) -> Result<u64> {
    let path = directory
        .strip_suffix('/')
        .filter(|s| !s.is_empty())
        .unwrap_or(directory);
    let stats = rustix::fs::statvfs(path).map_err(|_| ErrorCode::Unavailable)?;
    Ok(stats.f_bavail.saturating_mul(stats.f_frsize))
}

#[cfg(windows)]
fn free_bytes(directory: &str) -> Result<u64> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<u16> = directory.encode_utf16().chain([0]).collect();
    let mut available = 0;
    // SAFETY: The UTF-16 path is NUL-terminated and the output lives through the call.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, null_mut(), null_mut()) } == 0 {
        return Err(ErrorCode::Unavailable);
    }
    Ok(available)
}

fn require_durable_space(flush: u8, available: u64) -> Result<()> {
    if flush != 1 {
        return Err(ErrorCode::Unavailable);
    }
    if available < MIN_DISK_BYTES {
        return Err(ErrorCode::RateLimited);
    }
    Ok(())
}

pub(super) fn reserve(tx: &mut Transaction<'_>, bytes: usize) -> Result<()> {
    // The server only permits a local MySQL instance. Check the data volume,
    // which can differ from the service binary's current working directory.
    let (flush, directory): (u8, String) = tx
        .query_first("SELECT @@GLOBAL.innodb_flush_log_at_trx_commit,@@GLOBAL.datadir")
        .map_err(unavailable)?
        .ok_or(ErrorCode::Unavailable)?;
    require_durable_space(flush, free_bytes(&directory)?)?;
    tx.exec_drop(
        "UPDATE ripple_send_capacity SET pending_count=pending_count+1,pending_bytes=pending_bytes+?
         WHERE slot=1 AND pending_count<? AND pending_bytes+?<=?",
        (bytes, MAX_JOBS, bytes, MAX_BYTES),
    ).map_err(unavailable)?;
    if tx.affected_rows() != 1 {
        return Err(ErrorCode::RateLimited);
    }
    Ok(())
}

pub(super) fn release(tx: &mut Transaction<'_>, bytes: usize) -> Result<()> {
    tx.exec_drop(
        "UPDATE ripple_send_capacity SET pending_count=pending_count-1,pending_bytes=pending_bytes-?
         WHERE slot=1 AND pending_count>0 AND pending_bytes>=?",
        (bytes, bytes),
    ).map_err(unavailable)?;
    if tx.affected_rows() != 1 {
        return Err(ErrorCode::Internal);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_lazy_flush_or_too_little_space_before_promising_acceptance() {
        assert_eq!(
            require_durable_space(0, u64::MAX),
            Err(ErrorCode::Unavailable)
        );
        assert_eq!(
            require_durable_space(2, u64::MAX),
            Err(ErrorCode::Unavailable)
        );
        assert_eq!(
            require_durable_space(1, MIN_DISK_BYTES - 1),
            Err(ErrorCode::RateLimited)
        );
        assert!(require_durable_space(1, MIN_DISK_BYTES).is_ok());
        assert!(free_bytes(std::env::temp_dir().to_str().unwrap()).is_ok());
    }
}
