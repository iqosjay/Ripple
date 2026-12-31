//! Local outgoing rows have their own ID namespace. Only an echo from the
//! signed-in sender or an explicit deletion can retire a sent row.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ripple_client_core::{rl::SendState, DeliveryRecord};
use std::collections::{HashMap, HashSet};

pub(super) fn sending(c: &Client, operation: &[u8], text: Option<&str>) -> Value {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    json!({"id":URL_SAFE_NO_PAD.encode(operation), "sender":c.user_id(), "time":now,
        "text":text.unwrap_or("[附件]"), "kind":if text.is_some() {"text"} else {"file"},
        "delivery":"发送中…", "read":false})
}

fn label(record: &DeliveryRecord) -> &'static str {
    match record.state {
        SendState::Accepted => "已受理",
        SendState::Sent => "已发送",
        SendState::Failed => match rl::ErrorCode::try_from(record.failure) {
            Ok(rl::ErrorCode::Conflict) => "发送失败 · 设备已变化，请重新发送",
            Ok(rl::ErrorCode::PermissionDenied | rl::ErrorCode::NotContact) => {
                "发送失败 · 请检查好友关系"
            }
            Ok(rl::ErrorCode::SessionReplaced | rl::ErrorCode::Unauthenticated) => {
                "发送失败 · 登录已失效"
            }
            Ok(rl::ErrorCode::NotFound) => "发送失败 · 附件不可用",
            _ => "发送失败",
        },
        _ => "发送中…",
    }
}

fn outgoing(uid: i32, record: &DeliveryRecord) -> rl::ChatMessage {
    rl::ChatMessage {
        sender_id: uid,
        created_at: record.created_at,
        body: Some(record.body.clone()),
        ..Default::default()
    }
}

pub(in crate::desktop) fn preview(
    c: &Client,
    room: i32,
    tip: Option<&rl::ChatMessage>,
) -> Result<Option<(i64, String)>> {
    let uid = c.user_id();
    let records = c.delivery_records(room)?;
    let latest = records.iter().rev().find(|r| {
        !r.deleted
            && tip.is_none_or(|m| {
                m.created_at <= r.created_at
                    && !(m.sender_id == uid && m.client_message_id == r.operation)
            })
    });
    Ok(latest.map(|r| {
        (
            r.created_at,
            format!("[{}] {}", label(r), summary(&outgoing(uid, r))),
        )
    }))
}

pub(super) fn reconcile(
    c: &Client,
    room: i32,
    rows: &mut BTreeMap<i64, rl::ChatMessage>,
    partial: bool,
) -> Result<Vec<Value>> {
    let removed: HashSet<_> = c.deleted_messages(room)?.into_iter().collect();
    let records = c.delivery_records(room)?;
    project(c.user_id(), rows, &removed, records, partial, |id| {
        c.acknowledge_delivery(id)
    })
}

fn project(
    uid: i32,
    rows: &mut BTreeMap<i64, rl::ChatMessage>,
    removed: &HashSet<i64>,
    records: Vec<DeliveryRecord>,
    partial: bool,
    mut acknowledge: impl FnMut(&[u8]) -> Result,
) -> Result<Vec<Value>> {
    rows.retain(|id, _| !removed.contains(id));
    let echoes: HashMap<_, _> = rows
        .iter()
        .filter(|(_, m)| m.sender_id == uid)
        .map(|(&id, m)| (m.client_message_id.as_slice(), id))
        .collect();
    let mut local = Vec::new();
    for record in records {
        let sent = record.state == SendState::Sent;
        let deleted = record.deleted || removed.contains(&record.message_id);
        let echo = echoes.get(record.operation.as_slice());
        if deleted || echo.is_some() {
            if sent && (deleted || echo == Some(&record.message_id)) {
                acknowledge(&record.operation)?;
            }
            continue;
        }
        if sent
            && partial
            && rows
                .keys()
                .next()
                .is_some_and(|first| record.message_id < *first)
        {
            // The echo may be in an older page. Do not pin a historical row to the bottom.
            continue;
        }
        let mut item = message(&outgoing(uid, &record), uid, "");
        item["id"] = json!(URL_SAFE_NO_PAD.encode(&record.operation));
        item["delivery"] = json!(label(&record));
        item["failed"] = json!(record.state == SendState::Failed);
        local.push(item);
    }
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(op: u8, state: SendState, message_id: i64) -> DeliveryRecord {
        DeliveryRecord {
            operation: vec![op; 16],
            body: rl::MessageBody::default(),
            created_at: 123,
            message_id,
            state,
            failure: 0,
            deleted: false,
        }
    }

    #[test]
    fn only_own_echo_and_tombstone_retire_sent_records() {
        let mut rows = BTreeMap::new();
        for (id, sender) in [(1, 10001), (2, 10002), (3, 10001)] {
            rows.insert(
                id,
                rl::ChatMessage {
                    sender_id: sender,
                    client_message_id: vec![id as u8; 16],
                    ..Default::default()
                },
            );
        }
        let records = vec![
            record(1, SendState::Sent, 1),
            record(2, SendState::Accepted, 0),
            record(3, SendState::Sent, 3),
            record(4, SendState::Failed, 0),
            record(5, SendState::Sent, 5),
            record(6, SendState::Unspecified, 0),
        ];
        let mut retired = vec![];
        let local = project(
            10001,
            &mut rows,
            &HashSet::from([3]),
            records,
            false,
            |op| {
                retired.push(op[0]);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(retired, vec![1, 3]);
        assert!(!rows.contains_key(&3));
        assert_eq!(local.len(), 4);
        assert_eq!(local[0]["delivery"], "已受理");
        assert_eq!(local[1]["failed"], true);
        assert_eq!(local[2]["delivery"], "已发送");
        assert_eq!(local[3]["delivery"], "发送中…");
        assert_ne!(local[0]["id"], local[1]["id"]);
    }
}
