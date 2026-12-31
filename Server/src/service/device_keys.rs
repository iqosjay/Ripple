//! Public device keys live exactly as long as their login. The server never unwraps a message.
use base64::{engine::general_purpose::STANDARD, Engine};
use mysql::{prelude::Queryable, Pool, TxOpts};
use ripple_wire::{
    rl::{self, response::Payload as Response, ErrorCode},
    MAX_ACTIVE_SESSIONS,
};
use rl_runtime::Wire;

use super::{bot, conversation_service::PrivateChat};
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::{
        database::{connection, unavailable},
        mysql_messages::MysqlMessages,
    },
    session::Identity,
};

type Result<T> = std::result::Result<T, ErrorCode>;
type Slot = (i32, Vec<u8>, i64, i64, Option<Vec<u8>>);
// Even a full inbox with every device key must fit in a 1 MiB frame.
const MAX_CIPHERTEXT: usize = 4800;
const MAX_DRAFT_CIPHERTEXT: usize = 16384 + 28;
pub(super) const MAX_DRAFT: usize = 24576;

fn valid_key(bytes: &[u8]) -> bool {
    bytes.len() == 32 && bytes != [0; 32]
}

pub(super) fn publish(
    pool: &Pool,
    caller: &Identity,
    public_key: Vec<u8>,
    events: &super::change_events::ChangeEvents,
) -> Result<Response> {
    if !valid_key(&public_key) {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    let slot = (caller.key.user_id, caller.key.platform, &caller.session_id);
    let (expires, saved): (i64, Option<Vec<u8>>) = tx
        .exec_first(
            "SELECT expires_ms,public_key FROM ripple_sessions
             WHERE user_id=? AND platform=? AND session_id=? FOR UPDATE",
            slot,
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::SessionReplaced)?;
    if expires <= unix_millis() {
        return Err(ErrorCode::Unauthenticated);
    }
    let fresh = saved.is_none();
    if let Some(key) = saved {
        if key != public_key {
            return Err(ErrorCode::Conflict);
        }
    } else {
        tx.exec_drop(
            "UPDATE ripple_sessions SET public_key=? WHERE user_id=? AND platform=? AND session_id=?",
            (public_key, slot.0, slot.1, slot.2),
        ).map_err(|error| match error {
            mysql::Error::MySqlError(ref e) if e.code == 1062 => ErrorCode::Conflict,
            _ => unavailable(error),
        })?;
    }
    tx.commit().map_err(unavailable)?;
    if fresh {
        events.publish(&[caller.key.user_id]);
    }
    Ok(Response::PublishDeviceKey(rl::PublishDeviceKeyResponse {}))
}

struct Roster {
    devices: Vec<rl::DeviceKey>,
    sender: Vec<u8>,
}

// Lock both accounts in a stable order until commit. A login without a published key cannot
// receive yet. Offline devices remain recipients while their session can still be refreshed.
fn roster(tx: &mut impl Queryable, caller: &Identity, peer: i32, queued: bool) -> Result<Roster> {
    let uid = caller.key.user_id;
    let mut users = vec![uid];
    if peer != uid {
        users.push(peer);
        users.sort_unstable();
    }
    let mut devices = Vec::with_capacity(users.len() * MAX_ACTIVE_SESSIONS);
    let mut sender = None;
    for user_id in users {
        let slots: Vec<Slot> = tx
            .exec(
                "SELECT platform,session_id,expires_ms,refresh_expires_ms,public_key FROM ripple_sessions
                 WHERE user_id=? ORDER BY platform FOR SHARE",
                (user_id,),
            )
            .map_err(unavailable)?;
        let now = unix_millis();
        for (platform, session, access_until, refresh_until, key) in slots {
            if user_id == uid && platform == caller.key.platform && session == caller.session_id {
                // An accepted operation is bound to the login, not the short-lived access token.
                if (!queued && access_until <= now) || refresh_until <= now {
                    return Err(ErrorCode::Unauthenticated);
                }
                sender = Some(key.clone().ok_or(ErrorCode::Conflict)?);
            }
            if let Some(public_key) = key.filter(|_| refresh_until > now) {
                devices.push(rl::DeviceKey {
                    user_id,
                    public_key,
                });
            }
        }
    }
    devices.sort_unstable_by(|a, b| a.public_key.cmp(&b.public_key));
    Ok(Roster {
        devices,
        sender: sender.ok_or(ErrorCode::SessionReplaced)?,
    })
}

pub(super) fn get(pool: &Pool, caller: &Identity, peer: i32) -> Result<Response> {
    if peer == bot::ID {
        return Err(ErrorCode::PermissionDenied);
    }
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    if peer != caller.key.user_id {
        let pair =
            PrivateChat::new([caller.key.user_id, peer]).map_err(|_| ErrorCode::InvalidArgument)?;
        MysqlMessages::friends(pool.clone(), pair).authorize(&mut tx)?;
    }
    let devices = roster(&mut tx, caller, peer, false)?.devices;
    tx.commit().map_err(unavailable)?;
    Ok(Response::GetDeviceKeys(rl::GetDeviceKeysResponse {
        devices,
    }))
}

fn validate_shape(message: &rl::SealedMessage, draft: bool) -> Result<()> {
    let accounts = if draft { 1 } else { 2 };
    let limit = if draft {
        MAX_DRAFT_CIPHERTEXT
    } else {
        MAX_CIPHERTEXT
    };
    if !valid_key(&message.sender_key)
        || !(accounts..=accounts * MAX_ACTIVE_SESSIONS).contains(&message.keys.len())
        || !(28..=limit).contains(&message.ciphertext.len())
        || !(message.file_id.is_empty() || !draft && valid_id(&message.file_id))
        || message.keys.iter().any(|key| {
            !valid_key(&key.public_key)
                || !valid_key(&key.encapsulated)
                || key.wrapped_key.len() != 48
        })
        || message
            .keys
            .windows(2)
            .any(|keys| keys[0].public_key >= keys[1].public_key)
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

pub(crate) fn validate(
    tx: &mut impl Queryable,
    caller: &Identity,
    peer: i32,
    message: &rl::SealedMessage,
) -> Result<()> {
    validate_send(tx, caller, peer, message, false)
}

pub(crate) fn validate_send(
    tx: &mut impl Queryable,
    caller: &Identity,
    peer: i32,
    message: &rl::SealedMessage,
    queued: bool,
) -> Result<()> {
    validate_shape(message, peer == caller.key.user_id)?;
    let current = roster(tx, caller, peer, queued)?;
    if current.sender != message.sender_key {
        return Err(ErrorCode::PermissionDenied);
    }
    if !current.devices.iter().any(|device| device.user_id == peer)
        || current
            .devices
            .iter()
            .map(|d| &d.public_key)
            .ne(message.keys.iter().map(|k| &k.public_key))
    {
        return Err(ErrorCode::Conflict);
    }
    Ok(())
}

pub(super) fn validate_draft(tx: &mut impl Queryable, caller: &Identity, text: &str) -> Result<()> {
    if text.len() > MAX_DRAFT {
        return Err(ErrorCode::InvalidArgument);
    }
    let encoded = text
        .strip_prefix("e2e1:")
        .ok_or(ErrorCode::InvalidArgument)?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| ErrorCode::InvalidArgument)?;
    let message = rl::SealedMessage::decode(&bytes).map_err(|_| ErrorCode::InvalidArgument)?;
    validate(tx, caller, caller.key.user_id, &message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ripple_wire::{codec, rl::frame::Packet};

    #[test]
    fn full_inbox_and_draft_fit_with_all_login_slots_occupied() {
        let mut message = rl::SealedMessage {
            sender_key: vec![1; 32],
            keys: (1..=2 * MAX_ACTIVE_SESSIONS as u8)
                .map(|n| rl::SealedKey {
                    public_key: vec![n; 32],
                    encapsulated: vec![1; 32],
                    wrapped_key: vec![0; 48],
                })
                .collect(),
            ciphertext: vec![0; MAX_CIPHERTEXT],
            file_id: uuid::Uuid::new_v4().as_bytes().to_vec(),
        };
        validate_shape(&message, false).unwrap();
        let extra = rl::SealedKey {
            public_key: vec![255; 32],
            ..message.keys[0].clone()
        };
        message.keys.push(extra.clone());
        assert_eq!(
            validate_shape(&message, false),
            Err(ErrorCode::InvalidArgument)
        );
        message.keys.pop();
        let row = rl::Conversation {
            peer: Some(rl::conversation::Peer::UserId(10001)),
            last_message: Some(rl::ChatMessage {
                client_message_id: vec![0; 16],
                key: Some(rl::MessageKey::default()),
                my_receipt: Some(rl::Receipt {
                    delivered_at: Some(i64::MAX),
                    read_at: Some(i64::MAX),
                    ..Default::default()
                }),
                body: Some(rl::MessageBody {
                    content: Some(rl::message_body::Content::Sealed(message.clone())),
                }),
                ..Default::default()
            }),
            unread_count: u64::MAX,
            ..Default::default()
        };
        let page = rl::ListConversationsResponse {
            conversations: vec![row; 129],
            page: Some(rl::PageInfo::default()),
        };
        let frame = rl::Frame {
            request_id: 1,
            packet: Packet::Response(Response::ListConversations(page)),
        };
        codec::encode_at(&frame, ripple_wire::LAYER).unwrap();
        message.file_id.clear();
        message.keys.truncate(MAX_ACTIVE_SESSIONS);
        message.ciphertext.resize(MAX_DRAFT_CIPHERTEXT, 0);
        validate_shape(&message, true).unwrap();
        message.keys.push(extra);
        assert_eq!(
            validate_shape(&message, true),
            Err(ErrorCode::InvalidArgument)
        );
        message.keys.pop();
        let draft = format!("e2e1:{}", STANDARD.encode(message.encode_to_vec().unwrap()));
        assert!(draft.len() <= MAX_DRAFT);
        let page = rl::SyncDialogsResponse {
            dialogs: vec![
                rl::DialogState {
                    draft,
                    ..Default::default()
                };
                16
            ],
            ..Default::default()
        };
        let frame = rl::Frame {
            request_id: 1,
            packet: Packet::Response(Response::SyncDialogs(page)),
        };
        codec::encode_at(&frame, ripple_wire::LAYER).unwrap();
        message.ciphertext.push(0);
        assert_eq!(
            validate_shape(&message, true),
            Err(ErrorCode::InvalidArgument)
        );
    }
}
