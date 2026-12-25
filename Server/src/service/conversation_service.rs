//! Access policy for a private conversation. Never trust an ID supplied by a client.
use std::io;

#[derive(Clone, Copy)]
pub(crate) struct PrivateChat {
    pub(crate) id: i64,
    pub(crate) members: [i32; 2],
}

impl PrivateChat {
    pub(crate) fn new(mut members: [i32; 2]) -> io::Result<Self> {
        members.sort_unstable();
        let [low, high] = members;
        if low <= 0 || low == high {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid private chat members",
            ));
        }
        let id = (i64::from(high) << 32) | i64::from(low);
        Ok(Self { id, members })
    }

    pub(crate) fn can_read(&self, viewer: i32, conversation_id: i64) -> bool {
        conversation_id == self.id && self.members.contains(&viewer)
    }

    pub(crate) fn index(&self, viewer: i32) -> Result<usize, ripple_wire::pb::ErrorCode> {
        self.members
            .iter()
            .position(|&member| member == viewer)
            .ok_or(ripple_wire::pb::ErrorCode::PermissionDenied)
    }
}
