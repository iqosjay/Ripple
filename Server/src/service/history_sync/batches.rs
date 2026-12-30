use super::*;
use rl_runtime::Wire;
use std::collections::HashSet;

const LIMIT: usize = 64;
type Row = (i64, i64, i64, i32, Vec<u8>, i64, Vec<u8>);
type Capsule = (i64, i64, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);

impl Account<'_> {
    pub(super) fn grants(
        &self,
        tx: &mut impl Queryable,
        keys: &[rl::MessageKey],
    ) -> Result<Vec<rl::HistoryGrant>> {
        if keys.is_empty() {
            return Ok(vec![]);
        }
        if keys.len() > 128
            || keys
                .iter()
                .any(|k| k.conversation_id <= 0 || k.message_id <= 0)
        {
            return Err(ErrorCode::InvalidArgument);
        }
        let slots = vec!["(?,?)"; keys.len()].join(",");
        let mut args = vec![
            mysql::Value::from(self.user),
            mysql::Value::from(self.current.session.as_slice()),
        ];
        for k in keys {
            args.push(k.conversation_id.into());
            args.push(k.message_id.into());
        }
        let sql = format!(
            "SELECT g.conversation_id,g.message_id,g.ticket,g.source_key,g.encapsulated,g.wrapped_key
             FROM ripple_history_grants g JOIN ripple_message_copies c USING(user_id,conversation_id,message_id)
             JOIN ripple_conversations r ON r.conversation_id=c.conversation_id
             JOIN ripple_contacts f ON f.low_user=r.low_user_id AND f.high_user=r.high_user_id AND f.active_pair=1 AND f.state=2
             WHERE g.user_id=? AND g.target_session=? AND c.deleted_at_ms IS NULL
               AND (g.conversation_id,g.message_id) IN ({slots})"
        );
        tx.exec_map(sql, args,
            |(conversation_id, message_id, ticket, source_key, encapsulated, wrapped_key): Capsule| {
                rl::HistoryGrant {
                    key: Some(rl::MessageKey { conversation_id, message_id }),
                    ticket, source_key, encapsulated, wrapped_key,
                }
            },
        ).map_err(unavailable)
    }

    fn bounds(&self, tx: &mut impl Queryable, ticket: &[u8]) -> Result<(i64, i64)> {
        let item = self.ticket(tx, ticket)?;
        if item.state != SENDING || item.source_key != self.current.key {
            return Err(ErrorCode::PermissionDenied);
        }
        let sql = "SELECT after_seq,through_seq FROM ripple_history_transfers
                   WHERE user_id=? AND ticket=?";
        tx.exec_first(sql, (self.user, ticket))
            .map_err(unavailable)?
            .ok_or(ErrorCode::Conflict)
    }

    pub(super) fn batch(
        &self,
        tx: &mut impl Queryable,
        ticket: &[u8],
    ) -> Result<rl::HistoryBatchResponse> {
        let (after, end) = self.bounds(tx, ticket)?;
        let query = "SELECT c.sync_seq,c.conversation_id,c.message_id,m.sender_id,
                m.client_message_id,m.created_at_ms,m.body
             FROM ripple_message_copies c JOIN ripple_messages m USING(conversation_id,message_id)
             JOIN ripple_conversations r ON r.conversation_id=c.conversation_id
             JOIN ripple_contacts f ON f.low_user=r.low_user_id AND f.high_user=r.high_user_id AND f.active_pair=1 AND f.state=2
             WHERE c.user_id=? AND c.sync_seq>? AND c.sync_seq<=? AND c.deleted_at_ms IS NULL
             AND (c.conversation_id & 4294967295)>1 AND NOT m.body_erased ORDER BY c.sync_seq LIMIT ?";
        let rows: Vec<Row> = tx
            .exec(query, (self.user, after, end, LIMIT))
            .map_err(unavailable)?;
        let cursor = if rows.len() < LIMIT {
            end
        } else {
            rows.last().unwrap().0
        };
        let mut messages = Vec::new();
        let mut keys = Vec::new();
        for (_, conversation_id, message_id, sender_id, client_message_id, created_at, raw) in rows
        {
            let body = rl::MessageBody::decode(&raw).map_err(|_| ErrorCode::Internal)?;
            if !matches!(body.content, Some(rl::message_body::Content::Sealed(_))) {
                continue;
            }
            let key = rl::MessageKey {
                conversation_id,
                message_id,
            };
            keys.push(key);
            messages.push(rl::ChatMessage {
                key: Some(key),
                sender_id,
                client_message_id,
                created_at,
                body: Some(body),
                ..Default::default()
            });
        }
        Ok(rl::HistoryBatchResponse {
            messages,
            grants: self.grants(tx, &keys)?,
            cursor,
        })
    }

    pub(super) fn submit(
        &self,
        tx: &mut impl Queryable,
        input: rl::SubmitHistoryRequest,
    ) -> Result<bool> {
        if input.grants.len() > LIMIT {
            return Err(ErrorCode::InvalidArgument);
        }
        let (after, end) = self.bounds(tx, &input.ticket)?;
        if input.cursor > end || input.cursor < after || (input.cursor == after && end != after) {
            return Err(ErrorCode::Conflict);
        }
        // Re-check visibility under the copy lock. Deletions can race the device's work.
        let rows: Vec<(i64, i64)> = tx
            .exec(
                "SELECT c.conversation_id,c.message_id FROM ripple_message_copies c
                 JOIN ripple_conversations r ON r.conversation_id=c.conversation_id
                 JOIN ripple_contacts f ON f.low_user=r.low_user_id AND f.high_user=r.high_user_id AND f.active_pair=1 AND f.state=2
                 WHERE c.user_id=? AND c.sync_seq>? AND c.sync_seq<=? AND c.deleted_at_ms IS NULL
                   AND (c.conversation_id & 4294967295)>1 ORDER BY c.sync_seq LIMIT ? FOR SHARE",
                (self.user, after, input.cursor, LIMIT + 1),
            )
            .map_err(unavailable)?;
        if rows.len() > LIMIT {
            return Err(ErrorCode::Conflict);
        }
        let mut visible: HashSet<_> = rows.into_iter().collect();
        let target: Vec<u8> = tx
            .exec_first(
                "SELECT target_session FROM ripple_history_transfers WHERE user_id=? AND ticket=?",
                (self.user, &input.ticket),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Conflict)?;
        let mut accepted = 0i64;
        for g in input.grants {
            let k = g.key.ok_or(ErrorCode::InvalidArgument)?;
            if g.ticket != input.ticket
                || g.source_key != self.current.key
                || g.encapsulated.len() != 32
                || g.wrapped_key.len() != 48
            {
                return Err(ErrorCode::InvalidArgument);
            }
            if !visible.remove(&(k.conversation_id, k.message_id)) {
                continue;
            }
            // All submitted rows belong to the locked target login of the ticket.
            let insert = "INSERT INTO ripple_history_grants
                    (user_id,target_session,conversation_id,message_id,ticket,source_key,encapsulated,wrapped_key)
                    VALUES (?,?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE
                    ticket=?,source_key=?,encapsulated=?,wrapped_key=?";
            tx.exec_drop(
                insert,
                (
                    self.user,
                    &target,
                    k.conversation_id,
                    k.message_id,
                    &g.ticket,
                    &g.source_key,
                    &g.encapsulated,
                    &g.wrapped_key,
                    &g.ticket,
                    &g.source_key,
                    &g.encapsulated,
                    &g.wrapped_key,
                ),
            )
            .map_err(unavailable)?;
            accepted += 1;
        }
        tx.exec_drop(
            "UPDATE ripple_history_transfers SET after_seq=?,sent=sent+?,state=?
            WHERE user_id=? AND ticket=?",
            (
                input.cursor,
                accepted,
                if input.cursor == end { DONE } else { SENDING },
                self.user,
                &input.ticket,
            ),
        )
        .map_err(unavailable)?;
        Ok(input.cursor == end)
    }
}
