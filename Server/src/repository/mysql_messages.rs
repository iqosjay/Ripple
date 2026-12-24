//! MySQL backing for the two-account private chat. No global history is loaded on startup.
use std::io;

use mysql::{prelude::Queryable, Pool, TxOpts};
use prost::Message;
use ripple_wire::pb::{self, ErrorCode};

use super::database::{connection, unavailable};
use crate::{common::clock::unix_millis, service::conversation_service::PrivateChat};

pub(super) struct MysqlMessages {
    pool: Pool,
    conversation: i64,
    members: [i32; 2],
}

type StoredMessage = (i64, i64, i32, Vec<u8>, i64, Vec<u8>);

impl MysqlMessages {
    pub(super) fn new(pool: Pool, chat: &PrivateChat) -> io::Result<Self> {
        let storage = Self {
            pool,
            conversation: chat.id,
            members: chat.members,
        };
        storage.prepare().map_err(|_| {
            io::Error::other("Check MySQL permissions and apply the private chat migrations")
        })?;
        Ok(storage)
    }

    fn prepare(&self) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        let [low, high] = self.members;
        // Fail startup on missing migrations, before making a login challenge available.
        conn.query_drop(
            "SELECT m.sender_id, m.client_message_id, m.created_at_ms, m.body,
             c.user_id, c.sync_seq FROM ripple_messages m JOIN ripple_message_copies c
             USING (conversation_id, message_id) LIMIT 0",
        )
        .map_err(unavailable)?;
        conn.exec_drop(
            "INSERT INTO ripple_conversations (conversation_id, low_user_id, high_user_id)
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE conversation_id = conversation_id",
            (self.conversation, low, high),
        )
        .map_err(unavailable)?;
        self.watermark(&mut conn)?;
        Ok(())
    }

    fn watermark(&self, conn: &mut impl Queryable) -> Result<usize, ErrorCode> {
        let [low, high] = self.members;
        let id: i64 = conn
            .exec_first_opt(
                "SELECT last_message_id FROM ripple_conversations
                 WHERE conversation_id = ? AND low_user_id = ? AND high_user_id = ?",
                (self.conversation, low, high),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Internal)?;
        usize::try_from(id).map_err(|_| ErrorCode::Internal)
    }

    pub(super) fn latest(&self) -> Result<usize, ErrorCode> {
        self.watermark(&mut connection(&self.pool)?)
    }

    pub(super) fn append(
        &self,
        sender: i32,
        input: pb::SendMessageRequest,
    ) -> Result<pb::SendMessageResponse, ErrorCode> {
        if input.conversation_id != self.conversation || !self.members.contains(&sender) {
            return Err(ErrorCode::PermissionDenied);
        }
        let body = input
            .body
            .ok_or(ErrorCode::InvalidArgument)?
            .encode_to_vec();
        let operation = input.client_message_id.as_slice();
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        // Lock the conversation first. A concurrent retry must observe the winner's commit.
        // Rolling back releases the lock and reuses the sequence without leaving a gap.
        let last: i64 = tx
            .exec_first_opt(
                "SELECT last_message_id FROM ripple_conversations
                 WHERE conversation_id = ? FOR UPDATE",
                (self.conversation,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Internal)?;
        let existing: Option<(i64, i64, i64, Vec<u8>)> = tx
            .exec_first_opt(
                "SELECT conversation_id, message_id, created_at_ms, body FROM ripple_messages
                 WHERE sender_id = ? AND client_message_id = ?",
                (sender, operation),
            )
            .map_err(unavailable)?
            .transpose()
            .map_err(|_| ErrorCode::Internal)?;
        let (message_id, created_at) = if let Some((chat, id, created, stored)) = existing {
            if chat != self.conversation || body != stored {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            (id, created)
        } else {
            let id = last.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            let created = unix_millis();
            tx.exec_drop(
                "INSERT INTO ripple_messages
                 (conversation_id, message_id, sender_id, client_message_id, created_at_ms, body)
                 VALUES (?, ?, ?, ?, ?, ?)",
                (self.conversation, id, sender, operation, created, body),
            )
            .map_err(unavailable)?;
            self.add_copies(&mut tx, id)?;
            (id, created)
        };
        tx.commit().map_err(unavailable)?;
        Ok(pb::SendMessageResponse {
            key: Some(pb::MessageKey {
                conversation_id: self.conversation,
                message_id,
            }),
            created_at,
        })
    }

    fn add_copies(&self, tx: &mut impl Queryable, id: i64) -> Result<(), ErrorCode> {
        let [low, high] = self.members;
        tx.exec_drop(
            "INSERT INTO ripple_message_copies (user_id, sync_seq, conversation_id, message_id)
             VALUES (?, ?, ?, ?), (?, ?, ?, ?)",
            (
                low,
                id,
                self.conversation,
                id,
                high,
                id,
                self.conversation,
                id,
            ),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "UPDATE ripple_conversations SET last_message_id = ? WHERE conversation_id = ?",
            (id, self.conversation),
        )
        .map_err(unavailable)
    }

    pub(super) fn range(
        &self,
        viewer: i32,
        after: usize,
        limit: usize,
    ) -> Result<(usize, Vec<pb::ChatMessage>), ErrorCode> {
        if !self.members.contains(&viewer) {
            return Err(ErrorCode::PermissionDenied);
        }
        let mut conn = connection(&self.pool)?;
        // Copies are append-only here. Bound the second query by the captured commit watermark.
        let latest = self.watermark(&mut conn)?;
        let count = latest
            .checked_sub(after)
            .ok_or(ErrorCode::InvalidArgument)?
            .min(limit);
        if count == 0 {
            return Ok((latest, Vec::new()));
        }
        let rows = conn.exec_opt::<StoredMessage, _, _>(
            "SELECT c.sync_seq, m.message_id, m.sender_id, m.client_message_id, m.created_at_ms, m.body
             FROM ripple_message_copies c JOIN ripple_messages m USING (conversation_id, message_id)
             WHERE c.user_id = ? AND c.conversation_id = ? AND c.sync_seq > ? AND c.sync_seq <= ?
             ORDER BY c.sync_seq",
            (viewer, self.conversation, after, after + count),
        ).map_err(unavailable)?;
        if rows.len() != count {
            return Err(ErrorCode::Internal);
        }
        let mut messages = Vec::with_capacity(count);
        for (offset, row) in rows.into_iter().enumerate() {
            let (seq, message_id, sender_id, client_message_id, created_at, bytes) =
                row.map_err(|_| ErrorCode::Internal)?;
            if seq != (after + offset + 1) as i64
                || seq != message_id
                || !self.members.contains(&sender_id)
            {
                return Err(ErrorCode::Internal);
            }
            let body =
                pb::MessageBody::decode(bytes.as_slice()).map_err(|_| ErrorCode::Internal)?;
            messages.push(pb::ChatMessage {
                key: Some(pb::MessageKey {
                    conversation_id: self.conversation,
                    message_id,
                }),
                sender_id,
                client_message_id,
                created_at,
                body: Some(body),
                ..Default::default()
            });
        }
        Ok((latest, messages))
    }
}
