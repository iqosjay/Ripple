//! Group reads and writes use the same authorization path for memory and MySQL.
use super::database::{connection, unavailable};
use mysql::{prelude::Queryable, IsolationLevel, Pool, Transaction, TxOpts};
use ripple_wire::rl::{self, ErrorCode};
use rl_runtime::Wire;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

type Result<T> = std::result::Result<T, ErrorCode>;
type Replay = (Vec<u8>, Vec<u8>);
type MessageRow = (i64, i32, Vec<u8>, i64, Vec<u8>);

#[derive(Clone)]
pub(crate) struct Room {
    pub meta: rl::Group,
    pub last: i64,
}

#[derive(Clone)]
pub(crate) struct Member {
    pub user: i32,
    pub nickname: String,
    pub time: i64,
    pub muted: bool,
}

struct Period {
    member: Member,
    first: i64,
    until: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Memory {
    rooms: BTreeMap<i32, Room>,
    avatars: HashMap<i32, Vec<u8>>,
    periods: HashMap<i32, Vec<Period>>,
    messages: BTreeMap<(i32, i64), rl::ChatMessage>,
    requests: BTreeMap<i64, rl::JoinApplication>,
    next_request: i64,
    reads: BTreeMap<(i32, i64, i32), i64>,
    operations: HashMap<(i32, Vec<u8>), Replay>,
}

pub(crate) enum Groups {
    Memory(Box<Mutex<Memory>>),
    Mysql(Pool, i32),
}

impl Default for Groups {
    fn default() -> Self {
        Self::Memory(Box::default())
    }
}

pub(crate) enum Store<'a> {
    Memory(&'a mut Memory),
    Mysql(Transaction<'a>, i32),
}

impl Groups {
    pub(crate) fn mysql(pool: Pool, email: bool) -> Self {
        Self::Mysql(pool, if email { 2 } else { 1 })
    }

    pub(crate) fn transaction<T>(
        &self,
        write: bool,
        job: impl FnOnce(&mut Store<'_>) -> Result<T>,
    ) -> Result<T> {
        match self {
            Self::Memory(state) => {
                let mut data = state.lock().map_err(|_| ErrorCode::Internal)?;
                let mut store = Store::Memory(&mut data);
                job(&mut store)
            }
            Self::Mysql(pool, realm) => {
                let mut conn = connection(pool)?;
                // Writes take explicit actor/room locks. An absent retry key must not
                // take a gap lock that blocks other accounts from appending concurrently.
                let level = if write {
                    IsolationLevel::ReadCommitted
                } else {
                    IsolationLevel::RepeatableRead
                };
                let tx = conn
                    .start_transaction(TxOpts::default().set_isolation_level(Some(level)))
                    .map_err(unavailable)?;
                let mut store = Store::Mysql(tx, *realm);
                let value = job(&mut store)?;
                if let Store::Mysql(tx, _) = store {
                    tx.commit().map_err(unavailable)?;
                }
                Ok(value)
            }
        }
    }
}

type RoomRow = (i32, i32, String, i64, i64, String, Option<Vec<u8>>, i32);
fn room(
    (group_id, owner_id, name, revision, last, description, avatar_id, join_policy): RoomRow,
) -> Room {
    Room {
        meta: rl::Group {
            group_id,
            owner_id,
            name,
            revision,
            description,
            avatar_file_id: avatar_id.unwrap_or_default(),
            join_policy,
            ..Default::default()
        },
        last,
    }
}

impl Store<'_> {
    // Lock the actor before the room to serialize retries and enforce the per-account group limit.
    pub(crate) fn replay(&mut self, uid: i32, key: &[u8]) -> Result<Option<Replay>> {
        match self {
            Self::Memory(data) => Ok(data.operations.get(&(uid, key.to_vec())).cloned()),
            Self::Mysql(tx, realm) => {
                tx.exec_drop(
                    "INSERT INTO ripple_group_actors VALUES (?,?)
                     ON DUPLICATE KEY UPDATE user_id=user_id",
                    (*realm, uid),
                )
                .map_err(unavailable)?;
                tx.exec_first(
                    "SELECT request_digest,response FROM ripple_group_operations
                     WHERE realm=? AND user_id=? AND operation_id=?",
                    (*realm, uid, key),
                )
                .map_err(unavailable)
            }
        }
    }

    pub(crate) fn remember(
        &mut self,
        uid: i32,
        key: Vec<u8>,
        hash: Vec<u8>,
        response: rl::Response,
    ) -> Result<()> {
        let bytes = response.encode_to_vec().map_err(|_| ErrorCode::Internal)?;
        match self {
            Self::Memory(data) => {
                data.operations.insert((uid, key), (hash, bytes));
                Ok(())
            }
            Self::Mysql(tx, realm) => tx
                .exec_drop(
                    "INSERT INTO ripple_group_operations
                 (realm,user_id,operation_id,request_digest,response)
                 VALUES (?,?,?,?,?)",
                    (*realm, uid, key, hash, bytes),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn create(
        &mut self,
        uid: i32,
        name: String,
        description: String,
        jpeg: Vec<u8>,
        policy: i32,
    ) -> Result<Room> {
        let image = (!jpeg.is_empty()).then_some(jpeg);
        let avatar_id = image
            .as_ref()
            .map(|_| uuid::Uuid::new_v4().as_bytes().to_vec());
        match self {
            Self::Memory(data) => {
                let id = data
                    .rooms
                    .last_key_value()
                    .map_or(100000, |(&id, _)| id)
                    .checked_add(1)
                    .ok_or(ErrorCode::Unavailable)?;
                let entry = room((id, uid, name, 1, 0, description, avatar_id, policy));
                if let Some(bytes) = image {
                    data.avatars.insert(id, bytes);
                }
                data.rooms.insert(id, entry.clone());
                Ok(entry)
            }
            Self::Mysql(tx, realm) => {
                tx.exec_drop(
                    "INSERT INTO ripple_groups (realm,owner_id,name,description,avatar_id,avatar_jpeg,join_policy) VALUES (?,?,?,?,?,?,?)",
                    (*realm, uid, &name, &description, avatar_id.as_deref(), image.as_deref(),policy),
                )
                .map_err(unavailable)?;
                let id = tx
                    .last_insert_id()
                    .and_then(|n| i32::try_from(n).ok())
                    .ok_or(ErrorCode::Internal)?;
                Ok(room((id, uid, name, 1, 0, description, avatar_id, policy)))
            }
        }
    }

    // Load large blobs only for a member-authorized GetGroup, never for list or message writes.
    pub(crate) fn avatar(&mut self, room: &Room) -> Result<Vec<u8>> {
        let id = room.meta.group_id;
        if room.meta.avatar_file_id.is_empty() {
            return Ok(Vec::new());
        }
        match self {
            Self::Memory(data) => data.avatars.get(&id).cloned(),
            Self::Mysql(tx, realm) => tx.exec_first(
                "SELECT avatar_jpeg FROM ripple_groups WHERE realm=? AND group_id=? AND avatar_id=? AND NOT dissolved",
                (*realm, id, &room.meta.avatar_file_id),
            ).map_err(unavailable)?,
        }.ok_or(ErrorCode::Internal)
    }

    pub(crate) fn list(&mut self, uid: i32) -> Result<Vec<(rl::Group, bool)>> {
        match self {
            Self::Memory(data) => Ok(data
                .rooms
                .values()
                .filter_map(|room| {
                    if room.meta.dissolved {
                        return None;
                    }
                    let active = data
                        .periods
                        .get(&room.meta.group_id)?
                        .iter()
                        .find(|p| p.member.user == uid && p.until.is_none())?;
                    Some((room.meta.clone(), active.member.muted))
                })
                .collect()),
            Self::Mysql(tx, realm) => tx
                .exec_map(
                    "SELECT g.group_id,g.owner_id,g.name,g.revision,g.last_id,g.description,g.avatar_id,g.join_policy,p.muted
                 FROM ripple_groups g JOIN ripple_group_periods p ON p.group_id=g.group_id
                 WHERE g.realm=? AND p.user_id=? AND p.until_id IS NULL AND NOT g.dissolved
                 ORDER BY g.group_id",
                    (*realm, uid),
                    |(id, owner, name, revision, last, description, avatar_id, policy, muted)| {
                        (room((id, owner, name, revision, last, description, avatar_id,policy)).meta, muted)
                    },
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn get(&mut self, id: i32, write: bool) -> Result<Room> {
        if id <= 0 {
            return Err(ErrorCode::InvalidArgument);
        }
        match self {
            Self::Memory(data) => data.rooms.get(&id).filter(|r| !r.meta.dissolved).cloned(),
            Self::Mysql(tx, realm) => {
                let lock = if write { "FOR UPDATE" } else { "" };
                tx.exec_first(
                    format!(
                        "SELECT group_id,owner_id,name,revision,last_id,description,avatar_id,join_policy FROM ripple_groups
                         WHERE realm=? AND group_id=? AND NOT dissolved {lock}"
                    ),
                    (*realm, id),
                )
                .map_err(unavailable)?
                .map(room)
            }
        }
        .ok_or(ErrorCode::NotFound)
    }

    pub(crate) fn save(&mut self, mut entry: Room) -> Result<()> {
        let id = entry.meta.group_id;
        entry.meta.revision += 1;
        match self {
            Self::Memory(data) => {
                data.rooms.insert(id, entry);
                Ok(())
            }
            Self::Mysql(tx, realm) => tx
                .exec_drop(
                    "UPDATE ripple_groups SET name=?,join_policy=?,revision=?,last_id=?,dissolved=?
                 WHERE realm=? AND group_id=?",
                    (
                        entry.meta.name,
                        entry.meta.join_policy,
                        entry.meta.revision,
                        entry.last,
                        entry.meta.dissolved,
                        *realm,
                        id,
                    ),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn membership(&mut self, id: i32, uid: i32) -> Result<Option<bool>> {
        match self {
            Self::Memory(data) => Ok(data
                .periods
                .get(&id)
                .into_iter()
                .flatten()
                .find(|p| p.until.is_none() && p.member.user == uid)
                .map(|p| p.member.muted)),
            Self::Mysql(tx, _) => tx
                .exec_first(
                    "SELECT muted FROM ripple_group_periods WHERE group_id=? AND active_user=?",
                    (id, uid),
                )
                .map_err(unavailable),
        }
    }

    // Fetch public metadata once per roster, without resolving each visible message through user search.
    // Notifications and authorization paths still use the lightweight member rows.
    pub(crate) fn roster(&mut self, id: i32) -> Result<Vec<(rl::User, i64)>> {
        if let Self::Mysql(tx, _) = self {
            let rows: Vec<(i32, String, i64, Option<Vec<u8>>)> = tx
                .exec(
                    "SELECT m.user_id,m.nickname,m.joined_ms,p.profile
                 FROM ripple_group_periods m LEFT JOIN ripple_profiles p ON p.user_id=m.user_id
                 WHERE m.group_id=? AND m.until_id IS NULL ORDER BY m.period_id",
                    (id,),
                )
                .map_err(unavailable)?;
            return rows
                .into_iter()
                .map(|(user, nickname, time, profile)| {
                    let card = if let Some(profile) = profile {
                        super::profile_repository::decode(user, Some(profile))?
                    } else {
                        rl::User {
                            user_id: user,
                            nickname,
                            revision: 1,
                            ..Default::default()
                        }
                    };
                    Ok((card, time))
                })
                .collect();
        }
        Ok(self
            .members(id)?
            .into_iter()
            .map(|member| {
                let card = rl::User {
                    user_id: member.user,
                    nickname: member.nickname,
                    revision: 1,
                    ..Default::default()
                };
                (card, member.time)
            })
            .collect())
    }

    pub(crate) fn members(&mut self, id: i32) -> Result<Vec<Member>> {
        match self {
            Self::Memory(data) => Ok(data
                .periods
                .get(&id)
                .into_iter()
                .flatten()
                .filter(|p| p.until.is_none())
                .map(|p| p.member.clone())
                .collect()),
            Self::Mysql(tx, _) => tx
                .exec_map(
                    "SELECT g.user_id,COALESCE(p.nickname,g.nickname),g.joined_ms,g.muted FROM ripple_group_periods g LEFT JOIN ripple_profiles p ON p.user_id=g.user_id
                 WHERE group_id=? AND until_id IS NULL ORDER BY period_id",
                    (id,),
                    |(user, nickname, time, muted)| Member {
                        user,
                        nickname,
                        time,
                        muted,
                    },
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn join(&mut self, entry: &Room, member: Member) -> Result<i64> {
        let id = entry.meta.group_id;
        let first = entry.last + 1;
        match self {
            Self::Memory(data) => {
                let periods = data.periods.entry(id).or_default();
                periods.push(Period {
                    member,
                    first,
                    until: None,
                });
                Ok(periods.len() as i64)
            }
            Self::Mysql(tx, _) => {
                tx.exec_drop(
                    "INSERT INTO ripple_group_periods
                     (group_id,user_id,nickname,joined_ms,first_id) VALUES (?,?,?,?,?)",
                    (id, member.user, member.nickname, member.time, first),
                )
                .map_err(unavailable)?;
                tx.last_insert_id()
                    .and_then(|n| i64::try_from(n).ok())
                    .ok_or(ErrorCode::Internal)
            }
        }
    }

    pub(crate) fn leave(&mut self, entry: &Room, user: Option<i32>) -> Result<()> {
        let id = entry.meta.group_id;
        let end = entry.last + 1;
        match self {
            Self::Memory(data) => {
                for period in data.periods.entry(id).or_default() {
                    if period.until.is_none() && user.is_none_or(|u| u == period.member.user) {
                        period.until = Some(end);
                    }
                }
                Ok(())
            }
            Self::Mysql(tx, _) => tx
                .exec_drop(
                    "UPDATE ripple_group_periods SET until_id=?
                 WHERE group_id=? AND until_id IS NULL AND (? IS NULL OR user_id=?)",
                    (end, id, user, user),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn mute(&mut self, id: i32, uid: i32, value: bool) -> Result<()> {
        match self {
            Self::Memory(data) => {
                data.periods
                    .entry(id)
                    .or_default()
                    .iter_mut()
                    .find(|p| p.until.is_none() && p.member.user == uid)
                    .ok_or(ErrorCode::NotMember)?
                    .member
                    .muted = value;
                Ok(())
            }
            Self::Mysql(tx, _) => tx
                .exec_drop(
                    "UPDATE ripple_group_periods SET muted=?
                 WHERE group_id=? AND user_id=? AND until_id IS NULL",
                    (value, id, uid),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn append(&mut self, id: i32, number: i64, message: rl::ChatMessage) -> Result<()> {
        match self {
            Self::Memory(data) => {
                data.messages.insert((id, number), message);
                Ok(())
            }
            Self::Mysql(tx, _) => tx
                .exec_drop(
                    "INSERT INTO ripple_group_messages
                 (group_id,message_id,sender_id,client_id,sent_ms,body) VALUES (?,?,?,?,?,?)",
                    (
                        id,
                        number,
                        message.sender_id,
                        message.client_message_id,
                        message.created_at,
                        message
                            .body
                            .ok_or(ErrorCode::Internal)?
                            .encode_to_vec()
                            .map_err(|_| ErrorCode::Internal)?,
                    ),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn history(
        &mut self,
        id: i32,
        uid: i32,
        before: i64,
        newer: bool,
        limit: usize,
    ) -> Result<Vec<rl::ChatMessage>> {
        match self {
            Self::Memory(data) => {
                let periods = data.periods.get(&id).ok_or(ErrorCode::NotMember)?;
                let range = if newer {
                    (id, before.saturating_add(1))..(id, i64::MAX)
                } else {
                    (id, 1)..(id, before)
                };
                let rows = data.messages.range(range);
                let iter: Box<dyn Iterator<Item = _>> = if newer {
                    Box::new(rows)
                } else {
                    Box::new(rows.rev())
                };
                Ok(iter
                    .filter(|((_, n), _)| {
                        periods.iter().any(|p| {
                            p.member.user == uid
                                && p.first <= *n
                                && p.until.is_none_or(|end| *n < end)
                        })
                    })
                    .take(limit)
                    .map(|(_, message)| message.clone())
                    .collect())
            }
            Self::Mysql(tx, _) => {
                let (op, order) = if newer { (">", "ASC") } else { ("<", "DESC") };
                let rows: Vec<MessageRow> = tx.exec(
                    format!("SELECT message_id,sender_id,client_id,sent_ms,body FROM ripple_group_messages m
                     WHERE group_id=? AND message_id{op}? AND EXISTS (
                       SELECT 1 FROM ripple_group_periods p WHERE p.group_id=m.group_id AND p.user_id=?
                       AND p.first_id<=m.message_id
                       AND (p.until_id IS NULL OR m.message_id<p.until_id))
                     ORDER BY message_id {order} LIMIT ?"),(id,before,uid,limit as u64)).map_err(unavailable)?;
                rows.into_iter()
                    .map(|(number, sender_id, client_message_id, created_at, body)| {
                        Ok(rl::ChatMessage {
                            key: Some(rl::MessageKey {
                                conversation_id: id.into(),
                                message_id: number,
                            }),
                            sender_id,
                            client_message_id,
                            created_at,
                            body: Some(
                                rl::MessageBody::decode(&*body).map_err(|_| ErrorCode::Internal)?,
                            ),
                            ..Default::default()
                        })
                    })
                    .collect()
            }
        }
    }
}

#[path = "group_management.rs"]
mod management;
