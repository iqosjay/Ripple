//! All operations that append account events take the private conversation lock first.
use std::collections::HashMap;

use mysql::{prelude::Queryable, Params, TxOpts, Value};
use prost::Message;
use ripple_wire::pb::{self, ErrorCode};

use super::{connection, unavailable, MysqlMessages, Positions, StateRow, COPIES, STATE};
use crate::{
    common::clock::unix_millis,
    repository::message_state::{fingerprint, Action, Changes, EventKind, EventRef, MessageState},
};

type PreviousSend = (i64, i64, i64, Vec<u8>, bool);

impl MysqlMessages {
    fn lock(&self, tx: &mut impl Queryable) -> Result<i64, ErrorCode> {
        if self.require_friendship {
            self.lock_friends(tx)?;
        }
        tx.exec_first_opt(
            "SELECT last_message_id FROM ripple_conversations WHERE conversation_id = ? FOR UPDATE",
            (self.chat.id,),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::Internal)?
        .map_err(|_| ErrorCode::Internal)
    }

    fn record_events(
        &self,
        tx: &mut impl Queryable,
        positions: &mut Positions,
        events: &[EventRef],
    ) -> Result<(), ErrorCode> {
        if events.is_empty() {
            return Ok(());
        }
        let mut values = Vec::with_capacity(events.len() * 5);
        for event in events {
            let cursor = &mut positions[self.chat.index(event.viewer)?];
            *cursor = cursor.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            let seq = i64::try_from(*cursor).map_err(|_| ErrorCode::Unavailable)?;
            values.extend([
                Value::from(event.viewer),
                Value::from(seq),
                Value::from(self.chat.id),
                Value::from(event.id),
                Value::from(event.kind as i8),
            ]);
        }
        let rows = vec!["(?, ?, ?, ?, ?)"; events.len()].join(",");
        tx.exec_drop(
            format!("INSERT INTO ripple_message_events (user_id, sync_seq, conversation_id, message_id, event_kind) VALUES {rows}"),
            Params::Positional(values),
        ).map_err(unavailable)
    }

    pub(crate) fn append(
        &self,
        sender: i32,
        input: pb::SendMessageRequest,
    ) -> Result<(pb::SendMessageResponse, Positions), ErrorCode> {
        if !self.chat.can_read(sender, input.conversation_id) {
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
        let last = self.lock(&mut tx)?;
        let mut positions = self.positions(&mut tx)?;
        let existing: Option<PreviousSend> = tx
            .exec_first_opt(
                "SELECT conversation_id, message_id, created_at_ms, body, body_erased
             FROM ripple_messages WHERE sender_id = ? AND client_message_id = ?",
                (sender, operation),
            )
            .map_err(unavailable)?
            .transpose()
            .map_err(|_| ErrorCode::Internal)?;
        let (message_id, created_at) =
            if let Some((chat, id, created, stored, erased)) = existing {
                let same = if erased {
                    stored == fingerprint(&body)
                } else {
                    stored == body
                };
                if chat != self.chat.id || !same {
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
                    (self.chat.id, id, sender, operation, created, body),
                )
                .map_err(unavailable)?;
                let [low, high] = self.chat.members;
                let [left, right] = positions;
                tx.exec_drop(
                "INSERT INTO ripple_message_copies (user_id, sync_seq, conversation_id, message_id)
                 VALUES (?, ?, ?, ?), (?, ?, ?, ?)",
                (low, left + 1, self.chat.id, id, high, right + 1, self.chat.id, id),
            ).map_err(unavailable)?;
                let events = self.chat.members.map(|viewer| EventRef {
                    viewer,
                    id,
                    kind: EventKind::Message,
                });
                self.record_events(&mut tx, &mut positions, &events)?;
                tx.exec_drop(
                    "UPDATE ripple_conversations SET last_message_id = ? WHERE conversation_id = ?",
                    (id, self.chat.id),
                )
                .map_err(unavailable)?;
                (id, created)
            };
        tx.commit().map_err(unavailable)?;
        Ok((
            pb::SendMessageResponse {
                key: Some(pb::MessageKey {
                    conversation_id: self.chat.id,
                    message_id,
                }),
                created_at,
            },
            positions,
        ))
    }

    fn states(&self, tx: &mut impl Queryable, ids: &[i64]) -> Result<Vec<MessageState>, ErrorCode> {
        let parameters = std::iter::once(self.chat.id)
            .chain(ids.iter().copied())
            .map(Value::from)
            .collect();
        let placeholders = vec!["?"; ids.len()].join(",");
        let rows = tx.exec_opt::<StateRow, _, _>(
            format!("SELECT {STATE} {COPIES} WHERE m.conversation_id = ? AND m.message_id IN ({placeholders})"),
            Params::Positional(parameters),
        ).map_err(unavailable)?;
        let mut found = HashMap::with_capacity(rows.len());
        for row in rows {
            let state = self.state(row.map_err(|_| ErrorCode::Internal)?)?;
            found.insert(state.key.message_id, state);
        }
        ids.iter()
            .map(|id| found.remove(id).ok_or(ErrorCode::NotFound))
            .collect()
    }

    pub(crate) fn change(
        &self,
        actor: i32,
        ids: &[i64],
        action: Action<'_>,
    ) -> Result<(Vec<pb::Receipt>, Positions), ErrorCode> {
        self.chat.index(actor)?;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        self.lock(&mut tx)?;
        let mut positions = self.positions(&mut tx)?;
        if let Some((id, hash)) = action.operation() {
            let existing: Option<Vec<u8>> = tx.exec_first_opt(
                "SELECT request_digest FROM ripple_delete_operations WHERE user_id = ? AND operation_id = ?",
                (actor, id),
            ).map_err(unavailable)?.transpose().map_err(|_| ErrorCode::Internal)?;
            if let Some(stored) = existing {
                if stored != hash {
                    return Err(ErrorCode::IdempotencyMismatch);
                }
                tx.commit().map_err(unavailable)?;
                return Ok((Vec::new(), positions));
            }
            tx.exec_drop(
                "INSERT INTO ripple_delete_operations (user_id, operation_id, request_digest) VALUES (?, ?, ?)",
                (actor, id, hash.as_slice()),
            ).map_err(unavailable)?;
        }
        let changes = Changes::plan(actor, action, self.states(&mut tx, ids)?)?;
        let now = unix_millis();
        if !changes.events.is_empty() {
            if matches!(action, Action::Delete(_)) {
                tx.exec_batch(
                    "UPDATE ripple_message_copies SET deleted_at_ms = ?
                     WHERE conversation_id = ? AND message_id = ? AND user_id = ? AND deleted_at_ms IS NULL",
                    changes.events.iter().map(|event| (now, self.chat.id, event.id, event.viewer)),
                ).map_err(unavailable)?;
                tx.exec_batch(
                    "UPDATE ripple_messages SET body = UNHEX(SHA2(body, 256)), body_erased = TRUE
                     WHERE conversation_id = ? AND message_id = ? AND NOT body_erased",
                    changes.erase.iter().map(|id| (self.chat.id, id)),
                )
                .map_err(unavailable)?;
            } else {
                tx.exec_batch(
                    "UPDATE ripple_message_copies SET delivered_at_ms = ?, read_at_ms = ?
                     WHERE conversation_id = ? AND message_id = ? AND user_id = ?",
                    ids.iter()
                        .zip(&changes.receipts)
                        .map(|(id, row)| (row.delivered_at, row.read_at, self.chat.id, id, actor)),
                )
                .map_err(unavailable)?;
            }
            self.record_events(&mut tx, &mut positions, &changes.events)?;
        }
        tx.commit().map_err(unavailable)?;
        Ok((changes.receipts, positions))
    }
}
