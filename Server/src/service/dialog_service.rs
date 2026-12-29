//! A revision is scoped to one authenticated account. No draft is sent to a peer.
use super::{change_events::ChangeEvents, conversation_service::PrivateChat};
use crate::repository::database::{connection, unavailable};
use crate::session::Identity;
use mysql::{prelude::Queryable, Pool, TxOpts};
use ripple_wire::rl::{
    response::Payload as Response, DialogPatch, DialogState, ErrorCode, SyncDialogsRequest,
    SyncDialogsResponse,
};

const PAGE: usize = 16;
const FIELDS: &str = "conversation_id,revision,draft,pinned,muted,archived,hidden_through";
type Row = (i64, i64, Vec<u8>, bool, bool, bool, i64);
type Result<T> = std::result::Result<T, ErrorCode>;

fn decode(row: Row) -> Result<DialogState> {
    Ok(DialogState {
        conversation_id: row.0,
        revision: row.1,
        draft: String::from_utf8(row.2).map_err(|_| ErrorCode::Internal)?,
        pinned: row.3,
        muted: row.4,
        archived: row.5,
        hidden_through: row.6,
    })
}

fn authorize(tx: &mut impl Queryable, uid: i32, id: i64) -> Result<i64> {
    if id <= 0 {
        return Err(ErrorCode::InvalidArgument);
    }
    let last: Option<i64> = if id <= i64::from(i32::MAX) {
        tx.exec_first(
            "SELECT g.last_id FROM ripple_groups g JOIN ripple_group_periods p ON p.group_id=g.group_id
             WHERE g.realm=2 AND g.group_id=? AND NOT g.dissolved AND p.active_user=? FOR SHARE",
            (id,uid)
        )
    } else {
        let pair = PrivateChat::new([id as i32,(id>>32) as i32]).map_err(|_| ErrorCode::InvalidArgument)?;
        if !pair.can_read(uid,id) {
            return Err(ErrorCode::PermissionDenied);
        }
        let [low,high] = pair.members;
        tx.exec_first(
            "SELECT COALESCE(c.last_message_id,0) FROM ripple_contacts f LEFT JOIN ripple_conversations c ON c.conversation_id=?
             WHERE f.low_user=? AND f.high_user=? AND f.state=2 AND f.active_pair=1 FOR SHARE", (id,low,high)
        )
    }.map_err(unavailable)?;
    last.ok_or(ErrorCode::PermissionDenied)
}

fn private(id: i64) -> bool {
    id > i64::from(i32::MAX) && id as i32 != super::bot::ID
}

fn apply(row: &mut DialogState, patch: DialogPatch, last: i64) -> Result<()> {
    if patch.draft.is_none()
        && patch.pinned.is_none()
        && patch.muted.is_none()
        && patch.archived.is_none()
        && patch.hidden_through.is_none()
    {
        return Err(ErrorCode::InvalidArgument);
    }
    if let Some(text) = patch.draft {
        let max = if private(row.conversation_id) {
            super::device_keys::MAX_DRAFT
        } else {
            16384
        };
        if text.len() > max || text.contains('\0') {
            return Err(ErrorCode::InvalidArgument);
        }
        row.draft = text;
        if !row.draft.is_empty() {
            row.hidden_through = -1;
        }
    }
    if let Some(value) = patch.archived {
        row.archived = value;
        row.pinned = false;
    }
    if let Some(value) = patch.pinned {
        row.pinned = value;
    }
    if let Some(value) = patch.muted {
        row.muted = value;
    }
    if let Some(value) = patch.hidden_through {
        if !(-1..=last).contains(&value) {
            return Err(ErrorCode::InvalidArgument);
        }
        row.hidden_through = value;
        if value >= 0 {
            row.pinned = false;
            row.archived = false;
            row.draft.clear();
        }
    }
    Ok(())
}

pub(super) fn sync(
    pool: &Pool,
    identity: &Identity,
    input: SyncDialogsRequest,
    events: &ChangeEvents,
) -> Result<Response> {
    let uid = identity.key.user_id;
    let mut conn = connection(pool)?;
    let mut reply = SyncDialogsResponse::default();
    if let Some(patch) = input.patch {
        let id = patch.conversation_id;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let _: i32 = tx
            .exec_first(
                "SELECT user_id FROM ripple_contact_locks WHERE user_id=? FOR UPDATE",
                (uid,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::PermissionDenied)?;
        let last = authorize(&mut tx, uid, id)?;
        let old: Option<Row> = tx.exec_first(format!("SELECT {FIELDS} FROM ripple_dialogs WHERE user_id=? AND conversation_id=? FOR UPDATE"),(uid,id)).map_err(unavailable)?;
        let mut row = old.map(decode).transpose()?.unwrap_or(DialogState {
            conversation_id: id,
            hidden_through: -1,
            ..Default::default()
        });
        if row.revision != patch.expected_revision {
            reply.conflict = true;
        } else {
            if let Some(text) = patch.draft.as_deref().filter(|text| !text.is_empty()) {
                if private(id) {
                    super::device_keys::validate_draft(&mut tx, identity, text)?;
                }
            }
            let mute = patch.muted;
            apply(&mut row, patch, last)?;
            let latest: i64 = tx
                .exec_first(
                    "SELECT COALESCE(MAX(revision),0) FROM ripple_dialogs WHERE user_id=?",
                    (uid,),
                )
                .map_err(unavailable)?
                .ok_or(ErrorCode::Internal)?;
            row.revision = latest.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            tx.exec_drop(
                "INSERT INTO ripple_dialogs(user_id,conversation_id,revision,draft,pinned,muted,archived,hidden_through)
                 VALUES (?,?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE revision=new.revision,draft=new.draft,
                 pinned=new.pinned,muted=new.muted,archived=new.archived,hidden_through=new.hidden_through",
                (uid,id,row.revision,row.draft.as_bytes(),row.pinned,row.muted,row.archived,row.hidden_through)
            ).map_err(unavailable)?;
            if id <= i64::from(i32::MAX) && mute.is_some() {
                tx.exec_drop(
                    "UPDATE ripple_group_periods SET muted=? WHERE group_id=? AND active_user=?",
                    (row.muted, id, uid),
                )
                .map_err(unavailable)?;
            }
            tx.commit().map_err(unavailable)?;
            events.publish(&[uid]);
        }
        reply.dialogs.push(row);
    } else {
        if input.after_revision < 0 {
            return Err(ErrorCode::InvalidArgument);
        }
        let query = format!("SELECT {FIELDS} FROM ripple_dialogs WHERE user_id=? AND revision>? ORDER BY revision LIMIT ?");
        let rows: Vec<Row> = conn
            .exec(query, (uid, input.after_revision, (PAGE + 1) as u64))
            .map_err(unavailable)?;
        reply.more = rows.len() > PAGE;
        reply.dialogs = rows
            .into_iter()
            .take(PAGE)
            .map(decode)
            .collect::<Result<_>>()?;
    }
    Ok(Response::SyncDialogs(reply))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delete_is_a_watermark_and_cannot_hide_future_messages() {
        let mut state = DialogState {
            pinned: true,
            archived: true,
            muted: true,
            draft: "local".into(),
            ..Default::default()
        };
        let delete = |n| DialogPatch {
            hidden_through: Some(n),
            ..Default::default()
        };
        assert!(apply(&mut state, delete(10), 9).is_err());
        apply(&mut state, delete(9), 9).unwrap();
        assert_eq!(state.hidden_through, 9);
        assert!(!state.pinned && !state.archived && state.muted && state.draft.is_empty());
        apply(
            &mut state,
            DialogPatch {
                draft: Some(" 🌊 ".into()),
                ..Default::default()
            },
            9,
        )
        .unwrap();
        assert_eq!(state.hidden_through, -1);
        assert_eq!(state.draft, " 🌊 ");
    }
}
