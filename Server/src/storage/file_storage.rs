//! One in-memory object per upload. Publishing a file retains the same buffer.

use aws_lc_rs::digest;
use ripple_wire::pb::ErrorCode;

pub(crate) struct FileStorage {
    data: Vec<u8>,
    digest: digest::Context,
}

impl FileStorage {
    pub(crate) fn reserve(length: u64) -> Result<Self, ErrorCode> {
        let mut data = Vec::new();
        let size = usize::try_from(length).map_err(|_| ErrorCode::FileTooLarge)?;
        data.try_reserve_exact(size)
            .map_err(|_| ErrorCode::Unavailable)?;
        Ok(Self {
            data,
            digest: digest::Context::new(&digest::SHA256),
        })
    }

    pub(crate) fn append(&mut self, offset: usize, bytes: &[u8]) -> Result<(), ErrorCode> {
        if offset == self.data.len() {
            self.digest.update(bytes);
            self.data.extend_from_slice(bytes);
        } else if self.data.get(offset..offset + bytes.len()) != Some(bytes) {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        Ok(())
    }

    pub(crate) fn matches_digest(&self, expected: &[u8]) -> bool {
        self.digest.clone().finish().as_ref() == expected
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.data
    }
}
