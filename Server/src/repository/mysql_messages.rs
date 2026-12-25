//! MySQL storage scoped to one pair of private chat participants. No global history is loaded on startup.
use std::io;

use mysql::{prelude::Queryable, Pool};
use prost::Message;
use ripple_wire::pb::{self, ErrorCode};

use super::{
    database::{connection, unavailable},
    message_repository::Positions,
    message_state::{EventKind, MessageState},
};
use crate::{push, service::conversation_service::PrivateChat};

mod friends;
mod mutations;

pub(crate) struct MysqlMessages {
    require_friendship: bool,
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
type StoredEvent = (
    i64,
    i32,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    i64,
    i8,
    Vec<u8>,
    i64,
    Option<Vec<u8>>,
);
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
    pub(super) fn new(pool: Pool, chat: PrivateChat) -> io::Result<Self> {
        let storage = Self {
            pool,
            chat,
            require_friendship: false,
        };
        storage.prepare().map_err(|_| {
            io::Error::other("Check MySQL permissions and apply the private chat migrations")
        })?;
        Ok(storage)
    }

    fn prepare(&self) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        let [low, high] = self.chat.members;
        // Fail startup on missing migrations, before making a login challenge available.
        conn.query_drop(format!(
            "SELECT {STATE}, m.client_message_id, m.created_at_ms, m.body, m.body_erased, a.sync_seq {COPIES} LIMIT 0"
        )).map_err(unavailable)?;
        conn.query_drop(
            "SELECT user_id, operation_id, request_digest FROM ripple_delete_operations LIMIT 0",
        )
        .map_err(unavailable)?;
        conn.exec_drop(
            "INSERT INTO ripple_conversations (conversation_id, low_user_id, high_user_id)
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE conversation_id = conversation_id",
            (self.chat.id, low, high),
        )
        .map_err(unavailable)?;
        let last: usize = conn
            .exec_first_opt(
                "SELECT last_message_id FROM ripple_conversations
                 WHERE conversation_id = ? AND low_user_id = ? AND high_user_id = ?",
                (self.chat.id, low, high),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Internal)?;
        // An interrupted migration may have created the log without importing old messages.
        if self.positions(&mut conn)?.iter().any(|&seq| seq < last) {
            return Err(ErrorCode::Internal);
        }
        Ok(())
    }

    fn positions(&self, conn: &mut impl Queryable) -> Result<Positions, ErrorCode> {
        let [low, high] = self.chat.members;
        let (left, right): (usize, usize) = conn.exec_first_opt(
            "SELECT COALESCE((SELECT MAX(sync_seq) FROM ripple_message_events WHERE user_id = ?), 0),
                    COALESCE((SELECT MAX(sync_seq) FROM ripple_message_events WHERE user_id = ?), 0)",
            (low, high),
        ).map_err(unavailable)?.ok_or(ErrorCode::Internal)?.map_err(|_| ErrorCode::Internal)?;
        Ok([left, right])
    }

    pub(super) fn latest(&self) -> Result<Positions, ErrorCode> {
        self.positions(&mut connection(&self.pool)?)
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

    pub(super) fn get(
        &self,
        viewer: i32,
        id: i64,
    ) -> Result<(MessageState, pb::MessageBody), ErrorCode> {
        self.chat.index(viewer)?;
        // Verify the relationship and the visible copy in the same snapshot for every download chunk.
        let relationship = if self.require_friendship {
            " JOIN ripple_conversations c ON c.conversation_id=m.conversation_id
              JOIN ripple_contacts f ON f.low_user=c.low_user_id AND f.high_user=c.high_user_id
              AND f.active_pair=1 AND f.state=2"
        } else {
            ""
        };
        let row: VisibleMessage = connection(&self.pool)?.exec_first_opt(
            format!("SELECT {STATE}, m.body {COPIES} {relationship}
                WHERE m.conversation_id = ? AND m.message_id = ? AND NOT m.body_erased
                AND ((a.user_id = ? AND a.deleted_at_ms IS NULL) OR (r.user_id = ? AND r.deleted_at_ms IS NULL))"),
            (self.chat.id, id, viewer, viewer),
        ).map_err(unavailable)?.ok_or(ErrorCode::NotFound)?.map_err(|_| ErrorCode::Internal)?;
        let (id, author, a, r, delivered, read, body) = row;
        let state = self.state((id, author, a, r, delivered, read))?;
        let body = pb::MessageBody::decode(body.as_slice()).map_err(|_| ErrorCode::Internal)?;
        Ok((state, body))
    }

    pub(super) fn range(
        &self,
        viewer: i32,
        after: usize,
        limit: usize,
    ) -> Result<(usize, Vec<pb::SyncEvent>), ErrorCode> {
        let index = self.chat.index(viewer)?;
        let mut conn = connection(&self.pool)?;
        let latest = self.positions(&mut conn)?[index];
        let count = latest
            .checked_sub(after)
            .ok_or(ErrorCode::InvalidArgument)?
            .min(limit);
        if count == 0 {
            return Ok((latest, Vec::new()));
        }
        // Evaluate visibility and the event payload in one statement, including on replay.
        let rows = conn.exec_opt::<StoredEvent, _, _>(
            format!("SELECT {STATE}, e.sync_seq, e.event_kind, m.client_message_id, m.created_at_ms,
                CASE WHEN e.event_kind = 1 AND NOT m.body_erased
                    AND ((a.user_id = e.user_id AND a.deleted_at_ms IS NULL)
                         OR (r.user_id = e.user_id AND r.deleted_at_ms IS NULL))
                    THEN m.body END
                {COPIES}
                JOIN ripple_message_events e ON e.conversation_id = m.conversation_id AND e.message_id = m.message_id
                WHERE e.user_id = ? AND e.conversation_id = ? AND e.sync_seq > ? AND e.sync_seq <= ?
                ORDER BY e.sync_seq"),
            (viewer, self.chat.id, after, after + count),
        ).map_err(unavailable)?;
        if rows.len() != count {
            return Err(ErrorCode::Internal);
        }
        let mut events = Vec::with_capacity(count);
        for (offset, row) in rows.into_iter().enumerate() {
            let (id, author, a, r, delivered, read, seq, kind, client_message_id, created_at, body) =
                row.map_err(|_| ErrorCode::Internal)?;
            if seq != (after + offset + 1) as i64 {
                return Err(ErrorCode::Internal);
            }
            let kind = match kind {
                1 => EventKind::Message,
                2 => EventKind::Receipt,
                3 => EventKind::Deleted,
                _ => return Err(ErrorCode::Internal),
            };
            let state = self.state((id, author, a, r, delivered, read))?;
            events.push(push::event(seq, kind, viewer, state, || {
                let bytes = body.ok_or(ErrorCode::Internal)?;
                let body =
                    pb::MessageBody::decode(bytes.as_slice()).map_err(|_| ErrorCode::Internal)?;
                Ok(pb::ChatMessage {
                    key: Some(state.key),
                    sender_id: author,
                    client_message_id,
                    created_at,
                    body: Some(body),
                    ..Default::default()
                })
            })?);
        }
        Ok((latest, events))
    }
}
