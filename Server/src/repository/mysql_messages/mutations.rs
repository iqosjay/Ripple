//! All operations that append account events take the private conversation lock first.
use std::collections::HashMap;

use mysql::{prelude::Queryable, Params, TxOpts, Value};
use ripple_wire::rl::{self, ErrorCode};
use rl_runtime::Wire;

use super::{connection, unavailable, MysqlMessages, Positions, StateRow, COPIES, STATE};
use crate::{
    common::clock::unix_millis,
    repository::message_state::{fingerprint, Action, Changes, EventKind, EventRef, MessageState},
    service::bot::{self, Reply},
    session::Identity,
};

mod bot_context;
mod bot_jobs;
mod queue;
pub(crate) use bot_jobs::Job;

type PreviousSend = (i64, i64, i64, Vec<u8>, bool);

impl MysqlMessages {
    fn lock(&self, tx: &mut impl Queryable) -> Result<i64, ErrorCode> {
        self.lock_participants(tx)?;
        self.lock_room(tx)
    }

    fn lock_room(&self, tx: &mut impl Queryable) -> Result<i64, ErrorCode> {
        self.ensure_conversation(tx)?;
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

    // Under both contact locks a transport retry cannot create a second item or undo a deletion.
    fn previous_send(
        &self,
        tx: &mut impl Queryable,
        sender: i32,
        operation: &[u8],
        body: &[u8],
    ) -> Result<Option<(i64, i64)>, ErrorCode> {
        let existing: Option<PreviousSend> = tx
            .exec_first_opt(
                "SELECT conversation_id, message_id, created_at_ms, body, body_erased
                 FROM ripple_messages WHERE sender_id = ? AND client_message_id = ?",
                (sender, operation),
            )
            .map_err(unavailable)?
            .transpose()
            .map_err(|_| ErrorCode::Internal)?;
        let Some((chat, id, created, stored, erased)) = existing else {
            return Ok(None);
        };
        let same = if erased {
            stored == fingerprint(body)
        } else {
            stored == body
        };
        if chat != self.chat.id || !same {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        Ok(Some((id, created)))
    }

    pub(crate) fn record_call(
        &self,
        caller: i32,
        ended_at: i64,
        record: &rl::CallRecord,
    ) -> Result<(), ErrorCode> {
        let recipient = self.chat.members[1 - self.chat.index(caller)?];
        let body = rl::MessageBody {
            content: Some(rl::message_body::Content::Call(record.clone())),
        }
        .encode_to_vec()
        .map_err(|_| ErrorCode::Internal)?;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let last = self.lock(&mut tx)?;
        if self
            .queued_send(&mut tx, caller, &record.call_id, &body)?
            .is_some()
        {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        if self
            .previous_send(&mut tx, caller, &record.call_id, &body)?
            .is_none()
        {
            let id = last.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            let mut positions = self.positions(&mut tx)?;
            self.insert_message(
                &mut tx,
                &mut positions,
                caller,
                id,
                &record.call_id,
                ended_at,
                &body,
            )?;
            // Answering or declining is an explicit action. Missed calls should still alert the recipient.
            if matches!(
                record.result(),
                rl::CallState::Ended | rl::CallState::Rejected
            ) {
                tx.exec_drop(
                    "UPDATE ripple_message_copies SET delivered_at_ms=?, read_at_ms=?
                     WHERE conversation_id=? AND message_id=? AND user_id=?",
                    (ended_at, ended_at, self.chat.id, id, recipient),
                )
                .map_err(unavailable)?;
            }
            tx.exec_drop(
                "UPDATE ripple_conversations SET last_message_id=? WHERE conversation_id=?",
                (id, self.chat.id),
            )
            .map_err(unavailable)?;
        }
        tx.commit().map_err(unavailable)
    }

    pub(crate) fn append(
        &self,
        identity: &Identity,
        input: rl::SendMessageRequest,
        answer: Option<Reply>,
    ) -> Result<(rl::SendMessageResponse, bool), ErrorCode> {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let mut conn = connection(&self.pool)?;
            let mut tx = conn
                .start_transaction(TxOpts::default())
                .map_err(unavailable)?;
            self.lock_participants(&mut tx)?;
            if !self.waiting_for_queue(&mut tx, identity.key.user_id, &input)? {
                let response = self.append_locked(&mut tx, identity, input, answer, false)?;
                tx.commit().map_err(unavailable)?;
                return Ok(response);
            }
            // Do not pin either a participant lock or a connection behind a pending send.
            tx.rollback().map_err(unavailable)?;
            drop(conn);
            if Instant::now() >= deadline {
                return Err(ErrorCode::RateLimited);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn append_locked(
        &self,
        tx: &mut impl Queryable,
        identity: &Identity,
        input: rl::SendMessageRequest,
        answer: Option<Reply>,
        queued: bool,
    ) -> Result<(rl::SendMessageResponse, bool), ErrorCode> {
        let sender = identity.key.user_id;
        if !self.chat.can_read(sender, input.conversation_id) {
            return Err(ErrorCode::PermissionDenied);
        }
        let content = input.body.ok_or(ErrorCode::InvalidArgument)?;
        let body = content.encode_to_vec().map_err(|_| ErrorCode::Internal)?;
        let operation = input.client_message_id.as_slice();
        let existing = self.previous_send(tx, sender, operation, &body)?;
        let (message_id, created_at) = if let Some(previous) = existing {
            previous
        } else {
            let last = self.lock_room(tx)?;
            let mut positions = self.positions(tx)?;
            // Acknowledging an exact replay must not depend on today's list of devices.
            let peer = self.chat.members[1 - self.chat.index(sender)?];
            if peer != bot::ID {
                let Some(rl::message_body::Content::Sealed(message)) = content.content.as_ref()
                else {
                    return Err(ErrorCode::InvalidArgument);
                };
                crate::service::device_keys::validate_send(tx, identity, peer, message, queued)?;
                if !message.file_id.is_empty() {
                    crate::repository::durable_files::DurableFiles::claim_sealed(
                        tx,
                        sender,
                        &message.file_id,
                    )?;
                }
            }
            let id = last.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            let created = unix_millis();
            self.insert_message(tx, &mut positions, sender, id, operation, created, &body)?;
            // Commit the immediate reply or queue admission with the message. Replays skip both.
            let tail = if let Some(answer) = answer {
                let bot = crate::service::bot::ID;
                if !self.chat.members.contains(&bot) || sender == bot {
                    return Err(ErrorCode::PermissionDenied);
                }
                tx.exec_drop(
                    "UPDATE ripple_message_copies SET delivered_at_ms=?, read_at_ms=?
                         WHERE conversation_id=? AND message_id=? AND user_id=?",
                    (created, created, self.chat.id, id, bot),
                )
                .map_err(unavailable)?;
                let immediate = match answer {
                    Reply::Echo => Some(content),
                    Reply::EchoText(payload) => Some(bot::text(&payload)),
                    Reply::Immediate(message) => Some(bot::text(message)),
                    command => self.handle_bot(tx, sender, id, created, command)?,
                };
                if let Some(reply) = immediate {
                    self.insert_reply(tx, &mut positions, id, &reply)?
                } else {
                    id
                }
            } else {
                id
            };
            tx.exec_drop(
                "UPDATE ripple_conversations SET last_message_id = ? WHERE conversation_id = ?",
                (tail, self.chat.id),
            )
            .map_err(unavailable)?;
            (id, created)
        };
        Ok((
            self.sent(operation, message_id, created_at),
            existing.is_none(),
        ))
    }

    fn sent(&self, operation: &[u8], message_id: i64, created_at: i64) -> rl::SendMessageResponse {
        rl::SendMessageResponse {
            key: Some(rl::MessageKey {
                conversation_id: self.chat.id,
                message_id,
            }),
            created_at,
            client_message_id: operation.to_vec(),
            state: rl::SendState::Sent as i32,
            ..Default::default()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_message(
        &self,
        tx: &mut impl Queryable,
        positions: &mut Positions,
        sender: i32,
        id: i64,
        operation: &[u8],
        created: i64,
        body: &[u8],
    ) -> Result<(), ErrorCode> {
        tx.exec_drop(
            "INSERT INTO ripple_messages (conversation_id, message_id, sender_id, client_message_id, created_at_ms, body)
             VALUES (?, ?, ?, ?, ?, ?)",
            (self.chat.id, id, sender, operation, created, body),
        ).map_err(unavailable)?;
        let [low, high] = self.chat.members;
        let [left, right] = *positions;
        tx.exec_drop(
            "INSERT INTO ripple_message_copies (user_id, sync_seq, conversation_id, message_id)
             VALUES (?, ?, ?, ?), (?, ?, ?, ?)",
            (
                low,
                left + 1,
                self.chat.id,
                id,
                high,
                right + 1,
                self.chat.id,
                id,
            ),
        )
        .map_err(unavailable)?;
        let events = self.chat.members.map(|viewer| EventRef {
            viewer,
            id,
            kind: EventKind::Message,
        });
        self.record_events(tx, positions, &events)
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

    fn claim_delete(
        tx: &mut impl Queryable,
        actor: i32,
        id: &[u8],
        hash: [u8; 32],
    ) -> Result<bool, ErrorCode> {
        let existing: Option<Vec<u8>> = tx.exec_first_opt(
                "SELECT request_digest FROM ripple_delete_operations WHERE user_id = ? AND operation_id = ?",
                (actor, id),
            ).map_err(unavailable)?.transpose().map_err(|_| ErrorCode::Internal)?;
        if let Some(stored) = existing {
            if stored != hash {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok(false);
        }
        tx.exec_drop(
                "INSERT INTO ripple_delete_operations (user_id, operation_id, request_digest) VALUES (?, ?, ?)",
                (actor, id, hash.as_slice()),
            ).map_err(unavailable)?;
        Ok(true)
    }

    pub(crate) fn clear_private_history(
        &self,
        actor: i32,
        input: &rl::ClearPrivateHistoryRequest,
    ) -> Result<(), ErrorCode> {
        if !self.chat.can_read(actor, input.conversation_id) {
            return Err(ErrorCode::PermissionDenied);
        }
        let through = input.through_message_id;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        // Acquire the same contact and conversation locks as append before taking the cutoff.
        let last = self.lock(&mut tx)?;
        if through <= 0 || through > last {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut canonical = b"ClearPrivateHistory:".to_vec();
        canonical.extend(input.encode_to_vec().map_err(|_| ErrorCode::Internal)?);
        if !Self::claim_delete(&mut tx, actor, &input.operation_id, fingerprint(&canonical))? {
            return tx.commit().map_err(unavailable);
        }

        // Preserve contiguous per-account sync events without buffering the entire chat in RAM.
        let positions = self.positions(&mut tx)?;
        for (viewer, position) in self.chat.members.into_iter().zip(positions) {
            tx.exec_drop(
                "INSERT INTO ripple_message_events(user_id, sync_seq, conversation_id, message_id, event_kind)
                 SELECT user_id, ? + ROW_NUMBER() OVER (ORDER BY message_id), conversation_id, message_id, ?
                 FROM ripple_message_copies
                 WHERE user_id=? AND conversation_id=? AND message_id<=? AND deleted_at_ms IS NULL",
                (position, EventKind::Deleted as i8, viewer, self.chat.id, through),
            ).map_err(unavailable)?;
        }
        tx.exec_drop(
            "UPDATE ripple_message_copies SET deleted_at_ms=?
             WHERE conversation_id=? AND message_id<=? AND deleted_at_ms IS NULL",
            (unix_millis(), self.chat.id, through),
        )
        .map_err(unavailable)?;
        // Keep the request fingerprint and the sequence allocator for retries and future messages.
        tx.exec_drop(
            "UPDATE ripple_messages SET body=UNHEX(SHA2(body,256)), body_erased=TRUE
             WHERE conversation_id=? AND message_id<=? AND NOT body_erased",
            (self.chat.id, through),
        )
        .map_err(unavailable)?;
        tx.commit().map_err(unavailable)
    }

    pub(crate) fn change(
        &self,
        actor: i32,
        ids: &[i64],
        action: Action<'_>,
    ) -> Result<(Vec<rl::Receipt>, Positions), ErrorCode> {
        self.chat.index(actor)?;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        self.lock(&mut tx)?;
        let mut positions = self.positions(&mut tx)?;
        if let Some((id, hash)) = action.operation()? {
            if !Self::claim_delete(&mut tx, actor, id, hash)? {
                tx.commit().map_err(unavailable)?;
                return Ok((Vec::new(), positions));
            }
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
