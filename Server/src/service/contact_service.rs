//! Email contact requests use public account IDs only.
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::database::{connection, unavailable},
};
use mysql::{prelude::Queryable, Pool, Transaction, TxOpts};
use ripple_wire::rl::{
    self, request::Payload as Request, response::Payload as Response, ContactState, ErrorCode,
};

const LIMIT: usize = 129;
type Row = (i64, i32, i32, i32, i64, String);
type Decision = (i32, i32, Option<Vec<u8>>, i64);
type Result<T> = std::result::Result<T, ErrorCode>;

fn contact(
    (application_id, applicant_id, target_id, state, updated_at, remark): Row,
) -> rl::Contact {
    rl::Contact {
        application_id,
        applicant_id,
        target_id,
        state,
        updated_at,
        remark: if state == ContactState::Accepted as i32 {
            remark
        } else {
            String::new()
        },
        peer: None,
    }
}

fn list(tx: &mut Transaction<'_>, uid: i32, input: rl::ListContactsRequest) -> Result<Response> {
    let pagination = input.pagination.unwrap_or_default();
    if !pagination.snapshot_id.is_empty() {
        return Err(ErrorCode::CursorExpired);
    }
    let page = pagination.page.unwrap_or_default();
    let limit = if page.limit == 0 {
        LIMIT
    } else {
        LIMIT.min(page.limit as usize)
    };
    let after = if page.cursor.is_empty() {
        0
    } else {
        if page.cursor.len() != 12 || page.cursor[..4] != uid.to_be_bytes() {
            return Err(ErrorCode::InvalidArgument);
        }
        i64::from_be_bytes(
            page.cursor[4..]
                .try_into()
                .map_err(|_| ErrorCode::InvalidArgument)?,
        )
    };
    if after < 0 {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut rows: Vec<Row> = tx
        .exec(
            "SELECT application_id,applicant_id,target_id,state,updated_ms,
                IF(applicant_id=?,applicant_remark,target_remark) FROM ripple_contacts
         WHERE (applicant_id=? OR target_id=?) AND state IN (1,2) AND application_id>?
         ORDER BY application_id LIMIT ?",
            (uid, uid, uid, after, (limit + 1) as u64),
        )
        .map_err(unavailable)?;
    let has_more = rows.len() > limit;
    rows.truncate(limit);
    let next_cursor = if has_more {
        [
            uid.to_be_bytes().as_slice(),
            rows[limit - 1].0.to_be_bytes().as_slice(),
        ]
        .concat()
    } else {
        vec![]
    };
    // Only the current list grants a profile read. An operation ID must not
    // become a permanent lookup handle after an application was rejected.
    let mut contacts: Vec<_> = rows.into_iter().map(contact).collect();
    if !contacts.is_empty() {
        let ids: Vec<_> = contacts
            .iter()
            .map(|c| {
                if c.applicant_id == uid {
                    c.target_id
                } else {
                    c.applicant_id
                }
            })
            .collect();
        let marks = vec!["?"; ids.len()].join(",");
        let rows: Vec<(i32, Vec<u8>)> = tx
            .exec(
                format!("SELECT user_id,profile FROM ripple_profiles WHERE user_id IN ({marks})"),
                ids.clone(),
            )
            .map_err(unavailable)?;
        let mut map: std::collections::HashMap<_, _> = rows.into_iter().collect();
        for (contact, id) in contacts.iter_mut().zip(ids) {
            contact.peer = Some(crate::repository::profile_repository::decode(
                id,
                map.remove(&id),
            )?);
        }
    }
    Ok(Response::ListContacts(rl::ListContactsResponse {
        contacts,
        page: Some(rl::PageInfo {
            has_more,
            next_cursor,
        }),
    }))
}

fn submit(
    tx: &mut Transaction<'_>,
    uid: i32,
    input: rl::RequestContactRequest,
) -> Result<(Row, bool)> {
    let peer = input.target_id;
    if peer == super::bot::ID {
        return Err(ErrorCode::PermissionDenied);
    }
    if uid == peer || peer <= 0 || !valid_id(&input.operation_id) {
        return Err(ErrorCode::InvalidArgument);
    }
    // Serialize opposite-direction requests in the same order, including the per-user cap.
    for id in [uid.min(peer), uid.max(peer)] {
        let found: Option<i32> = tx
            .exec_first(
                "SELECT user_id FROM ripple_accounts WHERE user_id=? FOR SHARE",
                (id,),
            )
            .map_err(unavailable)?;
        if found.is_none() {
            return Err(ErrorCode::NotFound);
        }
        tx.exec_drop(
            "INSERT INTO ripple_contact_locks VALUES (?) ON DUPLICATE KEY UPDATE user_id=user_id",
            (id,),
        )
        .map_err(unavailable)?;
    }
    let key = input.operation_id;
    let retry: Option<(i64, i32, i64)> = tx
        .exec_first(
            "SELECT application_id,target_id,created_ms FROM ripple_contacts
         WHERE applicant_id=? AND request_id=?",
            (uid, &key),
        )
        .map_err(unavailable)?;
    if let Some((id, target, time)) = retry {
        if target != peer {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        return Ok((
            (
                id,
                uid,
                target,
                ContactState::Pending as i32,
                time,
                String::new(),
            ),
            false,
        ));
    }
    let active:Option<i64>=tx.exec_first(
        "SELECT application_id FROM ripple_contacts WHERE low_user=? AND high_user=? AND active_pair=1",
        (uid.min(peer),uid.max(peer)),
    ).map_err(unavailable)?;
    if active.is_some() {
        return Err(ErrorCode::Conflict);
    }
    for id in [uid, peer] {
        let count: Option<u64> = tx
            .exec_first(
                "SELECT COUNT(*) FROM ripple_contacts
             WHERE (applicant_id=? OR target_id=?) AND state IN (1,2)",
                (id, id),
            )
            .map_err(unavailable)?;
        if count.unwrap_or_default() >= LIMIT as u64 {
            return Err(ErrorCode::RateLimited);
        }
    }
    let now = unix_millis();
    tx.exec_drop(
        "INSERT INTO ripple_contacts(applicant_id,target_id,request_id,created_ms,updated_ms)
         VALUES (?,?,?,?,?)",
        (uid, peer, key, now, now),
    )
    .map_err(unavailable)?;
    let id = tx
        .last_insert_id()
        .and_then(|id| i64::try_from(id).ok())
        .ok_or(ErrorCode::Internal)?;
    Ok((
        (
            id,
            uid,
            peer,
            ContactState::Pending as i32,
            now,
            String::new(),
        ),
        true,
    ))
}

fn decide(
    tx: &mut Transaction<'_>,
    uid: i32,
    input: rl::DecideContactRequest,
) -> Result<(Row, bool)> {
    let key = input.operation_id;
    let id = input.application_id;
    if !valid_id(&key) || id <= 0 {
        return Err(ErrorCode::InvalidArgument);
    }
    let next = if input.accept.ok_or(ErrorCode::InvalidArgument)? {
        ContactState::Accepted
    } else {
        ContactState::Rejected
    } as i32;
    let (sender, state, prior, time): Decision = tx
        .exec_first(
            "SELECT applicant_id,state,decision_id,updated_ms FROM ripple_contacts
         WHERE application_id=? AND target_id=? FOR UPDATE",
            (id, uid),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::NotFound)?;
    if let Some(old) = prior {
        if old != key {
            return Err(ErrorCode::AlreadyDecided);
        }
        if state != next {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        return Ok(((id, sender, uid, state, time, String::new()), false));
    }
    let now = unix_millis();
    tx.exec_drop(
        "UPDATE ripple_contacts SET decision_id=?,state=?,updated_ms=? WHERE application_id=?",
        (key, next, now, id),
    )
    .map_err(|error| match error {
        mysql::Error::MySqlError(ref e) if e.code == 1062 => ErrorCode::IdempotencyMismatch,
        other => unavailable(other),
    })?;
    Ok(((id, sender, uid, next, now, String::new()), true))
}

fn normalized_remark(value: &str) -> Result<&str> {
    let trimmed = value.trim();
    if value.chars().any(char::is_control)
        || (!trimmed.is_empty() && !super::profile_service::valid_display_name(value))
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(trimmed)
}

pub(super) fn set_remark(
    pool: &Pool,
    uid: i32,
    input: rl::SetContactRemarkRequest,
    events: &super::change_events::ChangeEvents,
) -> Result<Response> {
    let peer = input.peer_id;
    if peer <= 0 || uid == peer {
        return Err(ErrorCode::InvalidArgument);
    }
    if peer == super::bot::ID {
        return Err(ErrorCode::PermissionDenied);
    }
    let remark = normalized_remark(&input.remark)?;
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    let (id, applicant, old): (i64, i32, String) = tx.exec_first(
        "SELECT application_id,applicant_id,IF(applicant_id=?,applicant_remark,target_remark)
         FROM ripple_contacts WHERE low_user=? AND high_user=? AND active_pair=1 AND state=2 FOR UPDATE",
        (uid, uid.min(peer), uid.max(peer)),
    ).map_err(unavailable)?.ok_or(ErrorCode::PermissionDenied)?;
    // Keep the relationship's shared timestamp unchanged. The other person
    // must not be able to observe private edits through a list refresh.
    if remark != old {
        let update = if uid == applicant {
            "UPDATE ripple_contacts SET applicant_remark=? WHERE application_id=?"
        } else {
            "UPDATE ripple_contacts SET target_remark=? WHERE application_id=?"
        };
        tx.exec_drop(update, (remark, id)).map_err(unavailable)?;
    }
    tx.commit().map_err(unavailable)?;
    if remark != old {
        events.publish(&[uid]);
    }
    Ok(Response::SetContactRemark(rl::SetContactRemarkResponse {}))
}

pub(super) fn request(
    pool: &Pool,
    uid: i32,
    request: Request,
    events: &super::change_events::ChangeEvents,
) -> Result<Response> {
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    let submit_request = matches!(request, Request::RequestContact(_));
    let (row, changed) = match request {
        Request::ListContacts(input) => {
            let reply = list(&mut tx, uid, input)?;
            tx.commit().map_err(unavailable)?;
            return Ok(reply);
        }
        Request::RequestContact(input) => submit(&mut tx, uid, input)?,
        Request::DecideContact(input) => decide(&mut tx, uid, input)?,
        _ => return Err(ErrorCode::UnsupportedMethod),
    };
    let record = contact(row);
    let recipients = [record.applicant_id, record.target_id];
    if changed {
        crate::repository::profile_notifications::invalidate(&mut tx, &recipients)?;
    }
    tx.commit().map_err(unavailable)?;
    if changed {
        events.publish(&recipients);
    }
    let contact = Some(record);
    Ok(if submit_request {
        Response::RequestContact(rl::RequestContactResponse { contact })
    } else {
        Response::DecideContact(rl::DecideContactResponse { contact })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remark_limits_count_unicode_scalars_and_allow_clearing() {
        let name = "🌊".repeat(32);
        assert_eq!(normalized_remark(&format!("  {name} ")), Ok(name.as_str()));
        assert_eq!(normalized_remark("　 "), Ok(""));
        for bad in ["\n", "a\tb", "\u{202e}abc", &"🌊".repeat(33)] {
            assert_eq!(normalized_remark(bad), Err(ErrorCode::InvalidArgument));
        }
    }
}
