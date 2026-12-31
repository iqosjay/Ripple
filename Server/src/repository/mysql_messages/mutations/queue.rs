//! The local InnoDB redo log is the durable queue. Admission commits separately,
//! while retirement and the message transaction share a single commit point.
use super::{connection, fingerprint, unavailable, unix_millis, Identity, MysqlMessages};
use crate::{service::device_keys, session::SessionKey};
use mysql::{prelude::Queryable, IsolationLevel, Pool, Transaction, TxOpts};
use ripple_wire::rl::{self, ErrorCode, SendMessageResponse, SendState};
use rl_runtime::Wire;

mod capacity;

type Result<T> = std::result::Result<T, ErrorCode>;
type Queued = (i64, Vec<u8>, Option<i32>);
type Head = (i64, i64, i32, Vec<u8>, i32, Vec<u8>, Vec<u8>, u32);

fn receipt(operation: &[u8], failure: Option<i32>) -> SendMessageResponse {
    SendMessageResponse {
        client_message_id: operation.to_vec(),
        state: if failure.is_some() {
            SendState::Failed
        } else {
            SendState::Accepted
        } as i32,
        failure: failure.unwrap_or_default(),
        ..Default::default()
    }
}

fn terminal(error: ErrorCode) -> bool {
    matches!(
        error,
        ErrorCode::InvalidArgument
            | ErrorCode::NotFound
            | ErrorCode::PermissionDenied
            | ErrorCode::Conflict
            | ErrorCode::Unauthenticated
            | ErrorCode::SessionReplaced
            | ErrorCode::IdempotencyMismatch
    )
}

fn backoff_ms(attempts: u32) -> i64 {
    (250_i64 << attempts.min(7)).min(30_000)
}

impl MysqlMessages {
    // All writers, including calls and synchronous sends, take the participant
    // locks in ascending order before inspecting either operation namespace.
    pub(super) fn queued_send(
        &self,
        tx: &mut impl Queryable,
        sender: i32,
        operation: &[u8],
        body: &[u8],
    ) -> Result<Option<SendMessageResponse>> {
        let found: Option<Queued> = tx
            .exec_first(
                "SELECT conversation_id,request_digest,failure FROM ripple_send_queue
             WHERE sender_id=? AND client_message_id=?",
                (sender, operation),
            )
            .map_err(unavailable)?;
        let Some((room, digest, failure)) = found else {
            return Ok(None);
        };
        if room != self.chat.id || digest != fingerprint(body) {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        Ok(Some(receipt(operation, failure)))
    }

    pub(super) fn waiting_for_queue(
        &self,
        tx: &mut impl Queryable,
        sender: i32,
        input: &rl::SendMessageRequest,
    ) -> Result<bool> {
        let body = input
            .body
            .as_ref()
            .ok_or(ErrorCode::InvalidArgument)?
            .encode_to_vec()
            .map_err(|_| ErrorCode::Internal)?;
        let operation = &input.client_message_id;
        if let Some(prior) = self.queued_send(tx, sender, operation, &body)? {
            return if prior.failure == 0 {
                Ok(true)
            } else {
                Err(prior.failure())
            };
        }
        let pending: Option<u8> = tx.exec_first(
            "SELECT 1 FROM ripple_send_queue WHERE conversation_id=? AND failure IS NULL LIMIT 1",
            (self.chat.id,),
        ).map_err(unavailable)?;
        // A completed operation is independent of later work in the same chat.
        Ok(pending.is_some() && self.previous_send(tx, sender, operation, &body)?.is_none())
    }

    pub(crate) fn send_status(&self, sender: i32, operation: &[u8]) -> Result<SendMessageResponse> {
        self.chat.index(sender)?;
        // One consistent read spans retirement. Never expose the stored body,
        // even if the message has been deleted or contact permission changed.
        let row: Option<(i64, i64, i64, Option<i32>)> = connection(&self.pool)?
            .exec_first(
                "SELECT conversation_id,message_id,created_at_ms,NULL FROM ripple_messages
             WHERE sender_id=? AND client_message_id=?
             UNION ALL
             SELECT conversation_id,0,0,failure FROM ripple_send_queue
             WHERE sender_id=? AND client_message_id=?",
                (sender, operation, sender, operation),
            )
            .map_err(unavailable)?;
        match row {
            Some((room, _, _, _)) if room != self.chat.id => Err(ErrorCode::IdempotencyMismatch),
            Some((_, 0, _, failure)) => Ok(receipt(operation, failure)),
            Some((_, id, time, _)) => Ok(self.sent(operation, id, time)),
            None => Ok(SendMessageResponse {
                client_message_id: operation.to_vec(),
                state: SendState::NotFound as i32,
                ..Default::default()
            }),
        }
    }

    pub(crate) fn admit(
        &self,
        identity: &Identity,
        input: &rl::SendMessageRequest,
        reserve_file: impl FnOnce(&mut Transaction<'_>, &[u8]) -> Result<()>,
    ) -> Result<SendMessageResponse> {
        let sender = identity.key.user_id;
        let peer = self.chat.members[1 - self.chat.index(sender)?];
        if input.conversation_id != self.chat.id || peer == crate::service::bot::ID {
            return Err(ErrorCode::PermissionDenied);
        }
        let content = input.body.as_ref().ok_or(ErrorCode::InvalidArgument)?;
        let Some(rl::message_body::Content::Sealed(message)) = &content.content else {
            return Err(ErrorCode::InvalidArgument);
        };
        let body = content.encode_to_vec().map_err(|_| ErrorCode::Internal)?;
        let operation = &input.client_message_id;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        self.lock_participants(&mut tx)?;
        if let Some((id, time)) = self.previous_send(&mut tx, sender, operation, &body)? {
            return Ok(self.sent(operation, id, time));
        }
        if let Some(previous) = self.queued_send(&mut tx, sender, operation, &body)? {
            return Ok(previous);
        }
        self.authorize(&mut tx)?;
        device_keys::validate(&mut tx, identity, peer, message)?;
        let file = (!message.file_id.is_empty()).then_some(message.file_id.as_slice());
        if let Some(id) = file {
            reserve_file(&mut tx, id)?;
        }
        capacity::reserve(&mut tx, body.len())?;
        let now = unix_millis();
        tx.exec_drop(
            "INSERT INTO ripple_send_queue
             (sender_id,client_message_id,conversation_id,request_digest,session_id,platform,body,file_id,accepted_ms,ready_ms)
             VALUES (?,?,?,?,?,?,?,?,?,?)",
            (sender, operation, self.chat.id, fingerprint(&body).as_slice(), &identity.session_id,
                identity.key.platform, &body, file, now, now),
        ).map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(receipt(operation, None))
    }

    // A row lock is the lease. A crashed process automatically loses its claim
    // and another worker can retry without guessing when a timeout has elapsed.
    pub(crate) fn deliver_next(pool: &Pool) -> Result<Option<Vec<i32>>> {
        let mut conn = connection(pool)?;
        let mut tx = conn
            .start_transaction(
                TxOpts::default().set_isolation_level(Some(IsolationLevel::ReadCommitted)),
            )
            .map_err(unavailable)?;
        let head: Option<Head> = tx
            .exec_first(
                "SELECT q.queue_id,q.conversation_id,q.sender_id,q.client_message_id,
                    q.platform,q.session_id,q.body,q.attempts
             FROM ripple_send_queue q
             WHERE q.failure IS NULL AND q.ready_ms<=?
               AND NOT EXISTS (SELECT 1 FROM ripple_send_queue older
                     WHERE older.conversation_id=q.conversation_id AND older.failure IS NULL
                       AND older.queue_id<q.queue_id)
             ORDER BY q.ready_ms,q.queue_id LIMIT 1 FOR UPDATE SKIP LOCKED",
                (unix_millis(),),
            )
            .map_err(unavailable)?;
        let Some((id, room, sender, operation, platform, session_id, body, attempts)) = head else {
            return Ok(None);
        };
        let chat = crate::service::conversation_service::PrivateChat::new([
            room as i32,
            (room >> 32) as i32,
        ])
        .map_err(|_| ErrorCode::Internal)?;
        let store = Self::friends(pool.clone(), chat);
        let identity = Identity {
            key: SessionKey {
                user_id: sender,
                platform,
            },
            session_id,
        };
        let input = rl::SendMessageRequest {
            conversation_id: room,
            client_message_id: operation,
            body: Some(rl::MessageBody::decode(body.as_slice()).map_err(|_| ErrorCode::Internal)?),
            ..Default::default()
        };
        tx.query_drop("SAVEPOINT before_send")
            .map_err(unavailable)?;
        let outcome = store
            .lock_participants(&mut tx)
            .and_then(|()| store.append_locked(&mut tx, &identity, input, None, true));
        let notify = match outcome {
            Ok(_) => {
                tx.exec_drop("DELETE FROM ripple_send_queue WHERE queue_id=?", (id,))
                    .map_err(unavailable)?;
                chat.members.to_vec()
            }
            Err(code) if terminal(code) => {
                tx.query_drop("ROLLBACK TO SAVEPOINT before_send")
                    .map_err(unavailable)?;
                tx.exec_drop(
                    "UPDATE ripple_send_queue SET failure=?,body=NULL,session_id=NULL,platform=NULL,file_id=NULL
                     WHERE queue_id=?",
                    (code as i32, id),
                ).map_err(unavailable)?;
                vec![sender]
            }
            Err(error) => {
                // Retry outside the failed transaction. A different worker may
                // already have retired the job, so never recreate it here.
                tx.rollback().map_err(unavailable)?;
                conn.exec_drop(
                    "UPDATE ripple_send_queue SET ready_ms=?,attempts=attempts+1
                     WHERE queue_id=? AND failure IS NULL AND attempts=?",
                    (unix_millis() + backoff_ms(attempts), id, attempts),
                )
                .map_err(unavailable)?;
                return Err(error);
            }
        };
        capacity::release(&mut tx, body.len())?;
        tx.commit().map_err(unavailable)?;
        Ok(Some(notify))
    }

    pub(crate) fn backlog(pool: &Pool) -> Result<(u64, u64, i64)> {
        connection(pool)?
            .query_first(
                "SELECT pending_count,pending_bytes,
             COALESCE((SELECT MIN(accepted_ms) FROM ripple_send_queue WHERE failure IS NULL),0)
             FROM ripple_send_capacity WHERE slot=1",
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_and_failed_receipts_never_predict_a_message_key_or_time() {
        let id = [7; 16];
        for (code, state) in [
            (None, SendState::Accepted),
            (Some(ErrorCode::Conflict as i32), SendState::Failed),
        ] {
            let response = receipt(&id, code);
            assert_eq!(response.state(), state);
            assert_eq!(response.failure, code.unwrap_or_default());
            assert_eq!(response.client_message_id, id);
            assert!(response.key.is_none());
            assert_eq!(response.created_at, 0);
        }
    }

    #[test]
    fn transient_failures_keep_the_original_work_and_have_bounded_backoff() {
        assert!(terminal(ErrorCode::Conflict));
        assert!(terminal(ErrorCode::SessionReplaced));
        for error in [
            ErrorCode::Unavailable,
            ErrorCode::Internal,
            ErrorCode::RateLimited,
        ] {
            assert!(!terminal(error));
        }
        assert_eq!(backoff_ms(0), 250);
        assert_eq!(backoff_ms(1), 500);
        assert_eq!(backoff_ms(u32::MAX), 30_000);
    }
}
