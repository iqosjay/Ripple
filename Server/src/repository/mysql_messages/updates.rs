//! Each account owns one ordered event log. Resolve references against the current copy,
//! so even a replay from zero cannot disclose a message that has since been removed.
use super::*;
use crate::repository::message_state::EventKind;
use mysql::{IsolationLevel, Params, TxOpts, Value};
use ripple_wire::{rl::sync_event::Update, LAYER, MAX_FRAME_BYTES};

type Result<T> = std::result::Result<T, ErrorCode>;
type EventRow = (
    i64,
    i8,
    i64,
    i64,
    i32,
    Option<i64>,
    Option<i64>,
    bool,
    bool,
    Vec<u8>,
    i64,
    Option<Vec<u8>>,
);

const EVENTS: &str = "FROM ripple_message_events e
    JOIN ripple_message_copies v ON v.user_id=e.user_id
        AND v.conversation_id=e.conversation_id AND v.message_id=e.message_id
    JOIN ripple_messages m ON m.conversation_id=e.conversation_id AND m.message_id=e.message_id
    JOIN ripple_conversations c ON c.conversation_id=e.conversation_id
    LEFT JOIN ripple_contacts f ON f.low_user=c.low_user_id AND f.high_user=c.high_user_id
        AND f.active_pair=1 AND f.state=2";

impl MysqlMessages {
    pub(crate) fn updates(
        pool: &Pool,
        viewer: i32,
        input: rl::GetUpdatesRequest,
    ) -> Result<rl::GetUpdatesResponse> {
        let after = input.after_seq;
        if after < 0 || input.limit > 256 {
            return Err(ErrorCode::InvalidArgument);
        }
        let limit = if input.limit == 0 { 50 } else { input.limit };
        let mut conn = connection(pool)?;
        // Both bounds and the event rows must observe exactly the same set of commits.
        let mut tx = conn
            .start_transaction(
                TxOpts::default().set_isolation_level(Some(IsolationLevel::RepeatableRead)),
            )
            .map_err(unavailable)?;
        let (first, last): (i64, i64) = tx
            .exec_first_opt(
                "SELECT COALESCE(MIN(sync_seq),0), COALESCE(MAX(sync_seq),0)
                 FROM ripple_message_events WHERE user_id=?",
                (viewer,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Internal)?;
        if after > last || first > after.saturating_add(1) {
            return Err(ErrorCode::CursorExpired);
        }
        if after == last {
            tx.commit().map_err(unavailable)?;
            return Ok(rl::GetUpdatesResponse {
                through_seq: after,
                ..Default::default()
            });
        }
        let upper = last.min(after.saturating_add(i64::from(limit)));
        let rows = tx
            .exec_iter(
                format!(
                    "SELECT e.sync_seq,e.event_kind,m.conversation_id,m.message_id,m.sender_id,
                       r.delivered_at_ms,r.read_at_ms,v.deleted_at_ms IS NOT NULL,
                       f.active_pair IS NOT NULL,m.client_message_id,m.created_at_ms,
                       CASE WHEN e.event_kind=1 AND f.active_pair IS NOT NULL
                         AND v.deleted_at_ms IS NULL AND NOT m.body_erased THEN m.body END
                     {EVENTS}
                     JOIN ripple_message_copies r ON r.conversation_id=m.conversation_id
                       AND r.message_id=m.message_id
                       AND r.user_id=IF(m.sender_id=c.low_user_id,c.high_user_id,c.low_user_id)
                     WHERE e.user_id=? AND e.sync_seq>? AND e.sync_seq<=? ORDER BY e.sync_seq"
                ),
                (viewer, after, upper),
            )
            .map_err(unavailable)?;
        let events = rows.map(|row| {
            let fields =
                mysql::from_row_opt(row.map_err(unavailable)?).map_err(|_| ErrorCode::Internal)?;
            resolve(viewer, fields)
        });
        let reply = page(after, upper, last, events)?;
        tx.commit().map_err(unavailable)?;
        Ok(reply)
    }

    // Recheck the complete disclosure set in one query, including after a blocked socket write.
    pub(crate) fn updates_visible(
        conn: &mut impl Queryable,
        viewer: i32,
        sequences: &[i64],
    ) -> Result<bool> {
        if sequences.is_empty() {
            return Ok(true);
        }
        let slots = vec!["?"; sequences.len()].join(",");
        let params = std::iter::once(Value::from(viewer))
            .chain(sequences.iter().copied().map(Value::from))
            .collect();
        let visible: usize = conn
            .exec_first_opt(
                format!(
                    "SELECT COUNT(*) {EVENTS} WHERE e.user_id=? AND e.sync_seq IN ({slots})
                       AND f.active_pair IS NOT NULL AND v.deleted_at_ms IS NULL AND NOT m.body_erased"
                ),
                Params::Positional(params),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Internal)?;
        Ok(visible == sequences.len())
    }
}

fn resolve(viewer: i32, row: EventRow) -> Result<rl::SyncEvent> {
    let (
        sync_seq,
        kind,
        room,
        id,
        author,
        delivered_at,
        read_at,
        deleted,
        friend,
        operation,
        time,
        body,
    ) = row;
    let kind = match kind {
        n if n == EventKind::Message as i8 => EventKind::Message,
        n if n == EventKind::Receipt as i8 => EventKind::Receipt,
        n if n == EventKind::Deleted as i8 && deleted => EventKind::Deleted,
        _ => return Err(ErrorCode::Internal),
    };
    let chat =
        PrivateChat::new([room as i32, (room >> 32) as i32]).map_err(|_| ErrorCode::Internal)?;
    if !chat.can_read(viewer, room) {
        return Err(ErrorCode::Internal);
    }
    let state = MessageState {
        delivered_at,
        read_at,
        ..MessageState::new(chat, id, author).map_err(|_| ErrorCode::Internal)?
    };
    let update = if deleted {
        Update::Deleted(rl::MessagesDeleted {
            conversation_id: room,
            message_ids: vec![id],
        })
    } else if !friend {
        Update::Suppressed(rl::Suppressed {})
    } else if kind == EventKind::Receipt {
        if delivered_at.is_none() {
            return Err(ErrorCode::Internal);
        }
        Update::Receipt(rl::ReceiptChanged {
            receipt: Some(state.receipt()),
            author_summary: (viewer == author).then(|| state.summary()),
        })
    } else {
        let bytes = body.ok_or(ErrorCode::Internal)?;
        let body = rl::MessageBody::decode(&bytes).map_err(|_| ErrorCode::Internal)?;
        if body.content.is_none() {
            return Err(ErrorCode::Internal);
        }
        Update::Message(Box::new(rl::ChatMessage {
            key: Some(state.key),
            sender_id: author,
            client_message_id: operation,
            created_at: time,
            body: Some(body),
            my_receipt: (viewer == state.reader).then(|| state.receipt()),
            author_summary: (viewer == author).then(|| state.summary()),
        }))
    };
    Ok(rl::SyncEvent {
        sync_seq,
        update: Some(update),
    })
}

fn wire_size(value: &impl Wire) -> Result<usize> {
    value
        .encode_layer(MAX_FRAME_BYTES, &[], LAYER)
        .map(|bytes| bytes.len())
        .map_err(|_| ErrorCode::Internal)
}

fn page(
    after: i64,
    upper: i64,
    last: i64,
    events: impl Iterator<Item = Result<rl::SyncEvent>>,
) -> Result<rl::GetUpdatesResponse> {
    // RL vector counts, request IDs, cursors and booleans are fixed width. The length prefix
    // is outside the codec's budget, so only the event records change the frame body size.
    let mut left = MAX_FRAME_BYTES
        - wire_size(&rl::Frame {
            request_id: 1,
            packet: rl::FramePacket::Response(rl::Response::GetUpdates(Default::default())),
        })?;
    let mut reply = rl::GetUpdatesResponse {
        through_seq: after,
        ..Default::default()
    };
    for event in events {
        let event = event?;
        if event.sync_seq != reply.through_seq + 1 {
            eprintln!("GetUpdates: non-contiguous account event log");
            return Err(ErrorCode::Internal);
        }
        let mut size = wire_size(&event)?;
        // network::receipts::project omits exactly this key, never the standalone receipt key.
        if let Some(Update::Message(message)) = event.update.as_ref() {
            if let Some(receipt) = message.my_receipt.as_ref() {
                size -= wire_size(receipt.key.as_ref().ok_or(ErrorCode::Internal)?)?;
            }
        }
        if size > left {
            if reply.events.is_empty() {
                return Err(ErrorCode::Internal);
            }
            reply.has_more = true;
            return Ok(reply);
        }
        left -= size;
        reply.through_seq = event.sync_seq;
        reply.events.push(event);
    }
    if reply.through_seq != upper {
        eprintln!("GetUpdates: missing account event references");
        return Err(ErrorCode::Internal);
    }
    reply.has_more = reply.through_seq < last;
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(seq: i64, kind: EventKind) -> EventRow {
        (
            seq,
            kind as i8,
            (9 << 32) | 5,
            17,
            5,
            Some(100),
            Some(101),
            false,
            true,
            vec![7; 16],
            98,
            None,
        )
    }

    #[test]
    fn redaction_preserves_sequences_but_never_masks_invalid_references() {
        for kind in [EventKind::Message, EventKind::Receipt] {
            let mut fields = row(4, kind);
            fields.8 = false;
            let event = resolve(9, fields.clone()).unwrap();
            assert_eq!(event.sync_seq, 4);
            assert!(matches!(event.update, Some(Update::Suppressed(_))));
            fields.7 = true;
            let event = resolve(9, fields.clone()).unwrap();
            assert_eq!(event.sync_seq, 4);
            assert!(matches!(event.update, Some(Update::Deleted(_))));
            fields.1 = 42;
            assert_eq!(resolve(9, fields), Err(ErrorCode::Internal));
        }
        assert_eq!(
            resolve(9, row(1, EventKind::Deleted)),
            Err(ErrorCode::Internal)
        );
        assert_eq!(
            resolve(9, row(1, EventKind::Message)),
            Err(ErrorCode::Internal)
        );
        assert_eq!(
            resolve(7, row(1, EventKind::Receipt)),
            Err(ErrorCode::Internal)
        );
    }

    #[test]
    fn holes_and_short_reads_fail_the_entire_page() {
        let events = |ids: [i64; 2]| {
            ids.into_iter()
                .map(|id| resolve(5, row(id, EventKind::Receipt)))
        };
        assert_eq!(page(20, 23, 23, events([21, 23])), Err(ErrorCode::Internal));
        assert_eq!(page(20, 23, 23, events([21, 22])), Err(ErrorCode::Internal));
        let part = page(20, 22, 23, events([21, 22])).unwrap();
        assert!(part.has_more);
        assert_eq!(part.through_seq, 22);
    }

    fn incoming(seq: i64, length: usize) -> Result<rl::SyncEvent> {
        let mut fields = row(seq, EventKind::Message);
        fields.11 = Some(
            rl::MessageBody {
                content: Some(rl::message_body::Content::Text(rl::TextContent {
                    text: "a".repeat(length),
                    ..Default::default()
                })),
            }
            .encode_to_vec()
            .unwrap(),
        );
        resolve(9, fields)
    }

    fn frame_size(mut page: rl::GetUpdatesResponse) -> usize {
        for event in &mut page.events {
            let Some(Update::Message(message)) = &mut event.update else {
                panic!("missing message");
            };
            message.my_receipt.as_mut().unwrap().key = None;
        }
        rl::Frame {
            request_id: 27,
            packet: rl::FramePacket::Response(rl::Response::GetUpdates(page)),
        }
        .encode_layer(2 * MAX_FRAME_BYTES, &[], LAYER)
        .unwrap()
        .len()
    }

    #[test]
    fn byte_budget_counts_the_entire_projected_frame_and_never_returns_empty_more() {
        let events = (1..=256).map(|seq| incoming(seq, 4600));
        let mut result = page(0, 256, 256, events).unwrap();
        assert!(result.has_more);
        assert_eq!(result.events.len(), result.through_seq as usize);
        assert!(frame_size(result.clone()) <= MAX_FRAME_BYTES);
        result
            .events
            .push(incoming(result.through_seq + 1, 4600).unwrap());
        assert!(frame_size(result) > MAX_FRAME_BYTES);
        let oversized = std::iter::once(incoming(1, MAX_FRAME_BYTES));
        assert_eq!(page(0, 1, 1, oversized), Err(ErrorCode::Internal));
    }
}
