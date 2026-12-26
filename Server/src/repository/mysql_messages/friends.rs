//! Email accounts can participate in many simultaneous conversations.
use super::*;
use mysql::TxOpts;
use pb::response::Payload as Response;
type Result<T> = std::result::Result<T, ErrorCode>;
type Record = (StateRow, Vec<u8>, i64, Vec<u8>);
type Fields = (
    i64,
    i32,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Vec<u8>,
    i64,
    Vec<u8>,
);

fn unpack((id, sender, a, r, delivered, read, operation, time, body): Fields) -> Record {
    ((id, sender, a, r, delivered, read), operation, time, body)
}

fn pagination(
    input: Option<&pb::SnapshotPage>,
    viewer: i32,
    chat: i64,
    max: usize,
) -> Result<(usize, i64)> {
    if input.is_some_and(|r| !r.snapshot_id.is_empty()) {
        return Err(ErrorCode::CursorExpired);
    }
    let Some(page) = input.and_then(|r| r.page.as_ref()) else {
        return Ok((max, 0));
    };
    let limit = match page.limit {
        0 => max,
        n => max.min(n as usize),
    };
    if page.cursor.is_empty() {
        return Ok((limit, 0));
    }
    let bytes = &page.cursor;
    if bytes.len() != 20 || bytes[..4] != viewer.to_be_bytes() || bytes[4..12] != chat.to_be_bytes()
    {
        return Err(ErrorCode::InvalidArgument);
    }
    let pos = i64::from_be_bytes(
        bytes[12..]
            .try_into()
            .map_err(|_| ErrorCode::InvalidArgument)?,
    );
    if pos <= 0 {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok((limit, pos))
}

fn page(viewer: i32, chat: i64, pos: Option<i64>) -> pb::PageInfo {
    pb::PageInfo {
        has_more: pos.is_some(),
        next_cursor: pos
            .map(|id| {
                [
                    viewer.to_be_bytes().as_slice(),
                    chat.to_be_bytes().as_slice(),
                    id.to_be_bytes().as_slice(),
                ]
                .concat()
            })
            .unwrap_or_default(),
    }
}

// Preview-only clients receive a stable representation without a file handle.
fn display_body(bytes: &[u8], include_media: bool) -> Result<pb::MessageBody> {
    use pb::message_body::Content;
    let body = pb::MessageBody::decode(bytes).map_err(|_| ErrorCode::Internal)?;
    if include_media {
        return Ok(body);
    }
    let preview = match body.content.as_ref() {
        Some(Content::Text(_)) => return Ok(body),
        Some(Content::Image(_)) => "🖼️",
        Some(Content::Audio(_)) => "🎧",
        Some(Content::File(_)) => "🎬",
        _ => return Err(ErrorCode::Internal),
    };
    Ok(pb::MessageBody {
        content: Some(Content::Text(pb::TextContent {
            text: preview.to_owned(),
            mentions: vec![],
        })),
    })
}

impl MysqlMessages {
    pub(crate) fn friends(pool: Pool, chat: PrivateChat) -> Self {
        Self { pool, chat }
    }

    pub(crate) fn authorize(&self, tx: &mut impl Queryable) -> Result<()> {
        let [low, high] = self.chat.members;
        let state: Option<i32> = tx.exec_first(
            "SELECT state FROM ripple_contacts WHERE low_user=? AND high_user=? AND active_pair=1 FOR SHARE",
            (low, high)
        ).map_err(unavailable)?;
        if state != Some(pb::ContactState::Accepted as i32) {
            return Err(ErrorCode::PermissionDenied);
        }
        Ok(())
    }

    pub(super) fn lock_friends(&self, tx: &mut impl Queryable) -> Result<()> {
        // Two different pairs can advance the same account log. Lock both users in the same order as contact requests.
        for id in self.chat.members {
            let found: Option<i32> = tx
                .exec_first(
                    "SELECT user_id FROM ripple_contact_locks WHERE user_id=? FOR UPDATE",
                    (id,),
                )
                .map_err(unavailable)?;
            if found.is_none() {
                return Err(ErrorCode::PermissionDenied);
            }
        }
        self.authorize(tx)?;
        let [low, high] = self.chat.members;
        tx.exec_drop(
            "INSERT INTO ripple_conversations (conversation_id,low_user_id,high_user_id)
            VALUES (?,?,?) ON DUPLICATE KEY UPDATE conversation_id=conversation_id",
            (self.chat.id, low, high),
        )
        .map_err(unavailable)
    }

    fn project(
        &self,
        uid: i32,
        (row, client_message_id, created_at, body): Record,
        include_media: bool,
    ) -> Result<pb::ChatMessage> {
        let state = self.state(row)?;
        if !state.visible(uid) {
            return Err(ErrorCode::Internal);
        }
        Ok(pb::ChatMessage {
            key: Some(state.key),
            sender_id: state.author,
            client_message_id,
            created_at,
            body: Some(display_body(&body, include_media)?),
            my_receipt: (uid == state.reader).then(|| state.receipt()),
            author_summary: (uid == state.author).then(|| state.summary()),
        })
    }

    pub(crate) fn history(&self, uid: i32, input: pb::GetHistoryRequest) -> Result<Response> {
        let (limit, before) = pagination(input.pagination.as_ref(), uid, self.chat.id, 64)?;
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        self.authorize(&mut tx)?;
        let (rows, more, has_newer) = crate::repository::history::window(
            input.seek,
            (before != 0).then_some(before),
            limit,
            |pos, newer, n| {
                let (op, order) = if newer { (">", "ASC") } else { ("<", "DESC") };
                tx.exec::<Fields,_,_>(
                format!("SELECT {STATE},m.client_message_id,m.created_at_ms,m.body {COPIES}
                JOIN ripple_message_copies v ON v.conversation_id=m.conversation_id AND v.message_id=m.message_id
                WHERE v.user_id=? AND v.conversation_id=? AND v.deleted_at_ms IS NULL
                AND v.message_id{op}? AND NOT m.body_erased
                ORDER BY v.message_id {order} LIMIT ?"),
                (uid,self.chat.id,pos,n as u64)
            ).map_err(unavailable)
            },
        )?;
        tx.commit().map_err(unavailable)?;
        let messages = rows
            .into_iter()
            .map(|r| self.project(uid, unpack(r), input.include_media))
            .collect::<Result<Vec<_>>>()?;
        let pos = if more {
            messages.first().and_then(|m| m.key).map(|k| k.message_id)
        } else {
            None
        };
        Ok(Response::GetHistory(pb::GetHistoryResponse {
            has_newer,
            messages,
            page: Some(page(uid, self.chat.id, pos)),
        }))
    }

    pub(crate) fn inbox(
        pool: &Pool,
        uid: i32,
        input: &pb::ListConversationsRequest,
    ) -> Result<Response> {
        let (limit, after) = pagination(input.pagination.as_ref(), uid, 0, 129)?;
        // Project only the latest visible copy. No message bodies from other conversations enter the response.
        let mut rows = connection(pool)?.exec::<mysql::Row,_,_>(format!(
            "SELECT {STATE},m.client_message_id,m.created_at_ms,m.body,c.low_user_id,c.high_user_id,
              (SELECT MAX(e.sync_seq) FROM ripple_message_events e WHERE e.user_id=? AND e.conversation_id=m.conversation_id),
              (SELECT COUNT(*) FROM ripple_message_copies v JOIN ripple_messages t
                 ON t.conversation_id=v.conversation_id AND t.message_id=v.message_id
                 WHERE v.user_id=? AND v.conversation_id=m.conversation_id AND v.deleted_at_ms IS NULL
                 AND v.read_at_ms IS NULL AND t.sender_id<>?)
             {COPIES}
             JOIN ripple_conversations c ON c.conversation_id=m.conversation_id
             JOIN ripple_contacts f ON f.low_user=c.low_user_id AND f.high_user=c.high_user_id AND f.active_pair=1 AND f.state=2
             WHERE (f.applicant_id=? OR f.target_id=?) AND c.conversation_id>? AND NOT m.body_erased
               AND m.message_id=(SELECT MAX(v.message_id) FROM ripple_message_copies v
                 WHERE v.user_id=? AND v.conversation_id=c.conversation_id AND v.deleted_at_ms IS NULL)
             ORDER BY c.conversation_id LIMIT ?"),
             (uid,uid,uid,uid,uid,after,uid,(limit+1) as u64)
        ).map_err(unavailable)?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let mut conversations = Vec::with_capacity(rows.len());
        for mut row in rows {
            macro_rules! field {
                ($n:expr) => {
                    row.take_opt($n)
                        .ok_or(ErrorCode::Internal)?
                        .map_err(|_| ErrorCode::Internal)?
                };
            }
            let members: [i32; 2] = [field!(9), field!(10)];
            let chat = PrivateChat::new(members).map_err(|_| ErrorCode::Internal)?;
            let peer = members[1 - chat.index(uid)?];
            let fields: Fields = (
                field!(0),
                field!(1),
                field!(2),
                field!(3),
                field!(4),
                field!(5),
                field!(6),
                field!(7),
                field!(8),
            );
            let message = Self::friends(pool.clone(), chat).project(uid, unpack(fields), false)?;
            conversations.push(pb::Conversation {
                conversation_id: chat.id,
                r#type: pb::ConversationType::Private as i32,
                peer: Some(pb::conversation::Peer::UserId(peer)),
                unread_count: field!(12),
                last_visible_message_id: message.key.ok_or(ErrorCode::Internal)?.message_id,
                updated_at: message.created_at,
                revision: field!(11),
                last_message: Some(message),
                muted: false,
            });
        }
        let pos = if more {
            conversations.last().map(|c| c.conversation_id)
        } else {
            None
        };
        Ok(Response::ListConversations(pb::ListConversationsResponse {
            conversations,
            page: Some(page(uid, 0, pos)),
        }))
    }
}
