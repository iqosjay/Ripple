//! MySQL storage scoped to one pair of private chat participants. No global history is loaded on startup.

use mysql::{prelude::Queryable, Pool};
use ripple_wire::rl::{self, ErrorCode};
use rl_runtime::Wire;

use super::{
    database::{connection, unavailable},
    message_state::MessageState,
};
use crate::service::conversation_service::PrivateChat;

type Positions = [usize; 2];

mod friends;
mod mutations;
mod updates;
pub(crate) use mutations::Job;

pub(crate) struct MysqlMessages {
    pool: Pool,
    chat: PrivateChat,
}

// A private message has exactly one recipient. Receipt fields live on that copy.
const STATE: &str =
    "m.message_id, m.sender_id, a.deleted_at_ms, r.deleted_at_ms, r.delivered_at_ms, r.read_at_ms";
const COPIES: &str = "FROM ripple_messages m
    JOIN ripple_message_copies a ON a.conversation_id = m.conversation_id
        AND a.message_id = m.message_id AND a.user_id = m.sender_id
    JOIN ripple_message_copies r ON r.conversation_id = m.conversation_id
        AND r.message_id = m.message_id AND r.user_id <> m.sender_id";

type StateRow = (i64, i32, Option<i64>, Option<i64>, Option<i64>, Option<i64>);
type VisibleMessage = (
    i64,
    i32,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Vec<u8>,
);

impl MysqlMessages {
    fn positions(&self, conn: &mut impl Queryable) -> Result<Positions, ErrorCode> {
        let [low, high] = self.chat.members;
        let (left, right): (usize, usize) = conn.exec_first_opt(
            "SELECT COALESCE((SELECT MAX(sync_seq) FROM ripple_message_events WHERE user_id = ?), 0),
                    COALESCE((SELECT MAX(sync_seq) FROM ripple_message_events WHERE user_id = ?), 0)",
            (low, high),
        ).map_err(unavailable)?.ok_or(ErrorCode::Internal)?.map_err(|_| ErrorCode::Internal)?;
        Ok([left, right])
    }

    fn state(&self, row: StateRow) -> Result<MessageState, ErrorCode> {
        let (id, author, author_deleted, reader_deleted, delivered_at, read_at) = row;
        Ok(MessageState {
            author_deleted: author_deleted.is_some(),
            reader_deleted: reader_deleted.is_some(),
            delivered_at,
            read_at,
            ..MessageState::new(self.chat, id, author)?
        })
    }

    pub(crate) fn get(
        &self,
        viewer: i32,
        id: i64,
    ) -> Result<(MessageState, rl::MessageBody), ErrorCode> {
        self.chat.index(viewer)?;
        // Verify the relationship and the visible copy in the same snapshot for every download chunk.
        let relationship = " JOIN ripple_conversations c ON c.conversation_id=m.conversation_id
               JOIN ripple_contacts f ON f.low_user=c.low_user_id AND f.high_user=c.high_user_id
                  AND f.active_pair=1 AND f.state=2";
        let row: VisibleMessage = connection(&self.pool)?.exec_first_opt(
            format!("SELECT {STATE}, m.body {COPIES} {relationship}
                WHERE m.conversation_id = ? AND m.message_id = ? AND NOT m.body_erased
                AND ((a.user_id = ? AND a.deleted_at_ms IS NULL) OR (r.user_id = ? AND r.deleted_at_ms IS NULL))"),
            (self.chat.id, id, viewer, viewer),
        ).map_err(unavailable)?.ok_or(ErrorCode::NotFound)?.map_err(|_| ErrorCode::Internal)?;
        let (id, author, a, r, delivered, read, body) = row;
        let state = self.state((id, author, a, r, delivered, read))?;
        let body = rl::MessageBody::decode(body.as_slice()).map_err(|_| ErrorCode::Internal)?;
        Ok((state, body))
    }
}
