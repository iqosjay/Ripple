//! Mutable group settings, pending applications and per-message receipts.
//! All mutations are performed inside the caller's locked room transaction.
use super::*;
use std::collections::HashSet;

fn applicant(
    id: i64,
    group_id: i32,
    user_id: i32,
    nickname: String,
    updated_at: i64,
) -> pb::JoinApplication {
    pb::JoinApplication {
        application_id: id,
        group_id,
        applicant: Some(pb::User {
            user_id,
            nickname,
            ..Default::default()
        }),
        state: pb::JoinState::Pending as i32,
        updated_at,
    }
}

impl Store<'_> {
    pub(crate) fn set_avatar(&mut self, room: &mut Room, bytes: Vec<u8>) -> Result<()> {
        let group = room.meta.group_id;
        let jpeg = (!bytes.is_empty()).then_some(bytes);
        let key = jpeg
            .as_ref()
            .map(|_| uuid::Uuid::new_v4().as_bytes().to_vec());
        match self {
            Self::Memory(data) => match jpeg {
                Some(image) => {
                    data.avatars.insert(group, image);
                }
                None => {
                    data.avatars.remove(&group);
                }
            },
            Self::Mysql(tx, realm) => tx
                .exec_drop("UPDATE ripple_groups SET avatar_id=?,avatar_jpeg=? WHERE group_id=? AND realm=?", (key.as_deref(), jpeg, group, *realm))
                .map_err(unavailable)?,
        }
        room.meta.avatar_file_id = key.unwrap_or_default();
        Ok(())
    }

    pub(crate) fn requests(&mut self, group: i32) -> Result<Vec<pb::JoinApplication>> {
        match self {
            Self::Memory(data) => Ok(data.requests.values().filter(|v| v.group_id == group).cloned().collect()),
            Self::Mysql(tx, _) => tx
                .exec_map(
                    "SELECT a.application_id,a.user_id,COALESCE(p.nickname,a.nickname),a.requested_ms
                 FROM ripple_group_requests a LEFT JOIN ripple_profiles p ON p.user_id=a.user_id
                 WHERE a.group_id=? ORDER BY a.application_id",
                    (group,),
                    |(id, uid, name, time)| applicant(id, group, uid, name, time),
                )
                .map_err(unavailable),
        }
    }

    pub(crate) fn apply(&mut self, group: i32, member: Member) -> Result<pb::JoinApplication> {
        let pending = self.requests(group)?;
        if let Some(previous) = pending.iter().find(|a| {
            a.applicant
                .as_ref()
                .is_some_and(|u| u.user_id == member.user)
        }) {
            return Ok(previous.clone());
        }
        if pending.len() >= 128 {
            return Err(ErrorCode::Conflict);
        }
        let id = match self {
            Self::Memory(data) => {
                if data
                    .requests
                    .values()
                    .filter(|a| {
                        a.applicant
                            .as_ref()
                            .is_some_and(|u| u.user_id == member.user)
                    })
                    .count()
                    >= 64
                {
                    return Err(ErrorCode::Conflict);
                }
                data.next_request += 1;
                data.next_request
            }
            Self::Mysql(tx, _) => {
                let count: Option<u64> = tx
                    .exec_first(
                        "SELECT COUNT(*) FROM ripple_group_requests WHERE user_id=?",
                        (member.user,),
                    )
                    .map_err(unavailable)?;
                if count.unwrap_or_default() >= 64 {
                    return Err(ErrorCode::Conflict);
                }
                tx.exec_drop("INSERT INTO ripple_group_requests(group_id,user_id,nickname,requested_ms) VALUES(?,?,?,?)", (group, member.user, &member.nickname, member.time))
                    .map_err(unavailable)?;
                tx.last_insert_id()
                    .and_then(|id| i64::try_from(id).ok())
                    .ok_or(ErrorCode::Internal)?
            }
        };
        let row = applicant(id, group, member.user, member.nickname, member.time);
        if let Self::Memory(data) = self {
            data.requests.insert(id, row.clone());
        }
        Ok(row)
    }

    pub(crate) fn close_requests(&mut self, group: i32, application: Option<i64>) -> Result<()> {
        match self {
            Self::Memory(data) => {
                data.requests.retain(|id, a| a.group_id != group || application.is_some_and(|key| key != *id));
                Ok(())
            }
            Self::Mysql(tx, _) => tx
                .exec_drop("DELETE FROM ripple_group_requests WHERE group_id=? AND (? IS NULL OR application_id=?)", (group, application, application))
                .map_err(unavailable),
        }
    }

    // Avoid racing the applicant's own concurrent joins at the per-account limit.
    pub(crate) fn lock_applicant(&mut self, group: i32, id: i64, owner: i32) -> Result<()> {
        if let Self::Mysql(tx, realm) = self {
            let uid: Option<i32> = tx
                .exec_first(
                    "SELECT a.user_id FROM ripple_group_requests a JOIN ripple_groups g ON g.group_id=a.group_id
                 WHERE a.group_id=? AND a.application_id=? AND g.owner_id=? AND g.realm=?",
                    (group, id, owner, *realm),
                )
                .map_err(unavailable)?;
            if let Some(uid) = uid {
                tx.exec_drop("SELECT user_id FROM ripple_group_actors WHERE realm=? AND user_id=? FOR UPDATE", (*realm, uid)).map_err(unavailable)?;
            }
        }
        Ok(())
    }

    pub(crate) fn counts(&mut self, viewer: i32, groups: &mut [pb::Group]) -> Result<()> {
        match self {
            Self::Memory(data) => {
                for g in groups {
                    let id = g.group_id;
                    if viewer == g.owner_id {
                        g.pending_count =
                            data.requests.values().filter(|a| a.group_id == id).count() as u32;
                    }
                    g.unread_count = data
                        .messages
                        .range((id, 1)..=(id, i64::MAX))
                        .filter(|((_, n), m)| {
                            m.sender_id != viewer
                                && !data.reads.contains_key(&(id, *n, viewer))
                                && data.periods[&id].iter().any(|p| p.covers(viewer, *n))
                        })
                        .count() as u32;
                }
            }
            Self::Mysql(tx, realm) => {
                let rows: Vec<(i32, u64, u64)> = tx
                    .exec(
                        "SELECT g.group_id,IF(g.owner_id=?,(SELECT COUNT(*) FROM ripple_group_requests a WHERE a.group_id=g.group_id),0),
                     (SELECT COUNT(*) FROM ripple_group_periods p JOIN ripple_group_messages m ON m.group_id=p.group_id
                       AND m.message_id>=p.first_id AND (p.until_id IS NULL OR m.message_id<p.until_id)
                       LEFT JOIN ripple_group_reads r ON r.group_id=m.group_id AND r.message_id=m.message_id AND r.user_id=p.user_id
                       WHERE p.group_id=g.group_id AND p.user_id=? AND m.sender_id<>? AND r.user_id IS NULL)
                     FROM ripple_groups g JOIN ripple_group_periods x ON g.group_id=x.group_id
                     WHERE x.active_user=? AND g.realm=? AND NOT g.dissolved",
                        (viewer, viewer, viewer, viewer, *realm),
                    )
                    .map_err(unavailable)?;
                for (id, pending, unread) in rows {
                    if let Some(g) = groups.iter_mut().find(|g| g.group_id == id) {
                        g.pending_count = pending as u32;
                        g.unread_count = unread.min(i32::MAX as u64) as u32;
                    }
                }
            }
        }
        Ok(())
    }

    // Only count users who could actually see each message at send time.
    pub(crate) fn receipts(
        &mut self,
        id: i32,
        viewer: i32,
        items: &mut [pb::ChatMessage],
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let rows: Vec<(i64, u64, u64, Option<i64>)> = match self {
            Self::Memory(data) => items
                .iter()
                .filter_map(|m| {
                    let n = m.key?.message_id;
                    let recipients = data.periods[&id]
                        .iter()
                        .filter(|p| p.member.user != m.sender_id && p.covers(p.member.user, n))
                        .count();
                    Some((
                        n,
                        recipients as u64,
                        data.reads.range((id, n, 0)..=(id, n, i32::MAX)).count() as u64,
                        data.reads.get(&(id, n, viewer)).copied(),
                    ))
                })
                .collect(),
            Self::Mysql(tx, _) => {
                let mut params = vec![mysql::Value::from(viewer), id.into()];
                params.extend(
                    items
                        .iter()
                        .filter_map(|m| m.key.map(|k| k.message_id.into())),
                );
                tx.exec(
                    format!(
                        "SELECT m.message_id,(SELECT COUNT(*) FROM ripple_group_periods p WHERE p.group_id=m.group_id AND p.user_id<>m.sender_id
                       AND p.first_id<=m.message_id AND (p.until_id IS NULL OR m.message_id<p.until_id)),
                       (SELECT COUNT(*) FROM ripple_group_reads r WHERE r.group_id=m.group_id AND r.message_id=m.message_id),
                       (SELECT read_ms FROM ripple_group_reads r WHERE r.group_id=m.group_id AND r.message_id=m.message_id AND r.user_id=?)
                    FROM ripple_group_messages m WHERE m.group_id=? AND m.message_id IN ({})",
                        vec!["?"; items.len()].join(",")
                    ),
                    params,
                )
                .map_err(unavailable)?
            }
        };
        for item in items {
            let n = item.key.ok_or(ErrorCode::Internal)?.message_id;
            let &(_, recipients, count, time) =
                rows.iter().find(|r| r.0 == n).ok_or(ErrorCode::Internal)?;
            if item.sender_id == viewer {
                item.author_summary = Some(pb::ReceiptSummary {
                    recipients: recipients as u32,
                    read: count as u32,
                    delivered: count as u32,
                });
            } else {
                item.my_receipt = Some(pb::Receipt {
                    key: item.key,
                    user_id: viewer,
                    read_at: time,
                    delivered_at: time,
                });
            }
        }
        Ok(())
    }

    pub(crate) fn mark_read(
        &mut self,
        id: i32,
        uid: i32,
        ids: &[i64],
        now: i64,
    ) -> Result<(Vec<pb::Receipt>, bool)> {
        if ids.is_empty()
            || ids.len() > 64
            || ids.iter().any(|&n| n <= 0)
            || ids.iter().collect::<HashSet<_>>().len() != ids.len()
        {
            return Err(ErrorCode::InvalidArgument);
        }
        let mut changed = false;
        let times: HashMap<i64, i64> = match self {
            Self::Memory(data) => {
                if ids.iter().any(|&n| {
                    !data.periods[&id].iter().any(|p| p.covers(uid, n))
                        || data
                            .messages
                            .get(&(id, n))
                            .is_none_or(|m| m.sender_id == uid)
                }) {
                    return Err(ErrorCode::PermissionDenied);
                }
                ids.iter()
                    .map(|&n| {
                        (
                            n,
                            *data.reads.entry((id, n, uid)).or_insert_with(|| {
                                changed = true;
                                now
                            }),
                        )
                    })
                    .collect()
            }
            Self::Mysql(tx, _) => {
                let slots = vec!["?"; ids.len()].join(",");
                let mut params = vec![mysql::Value::from(id), uid.into(), uid.into()];
                params.extend(ids.iter().copied().map(mysql::Value::from));
                let allowed: Option<u64> = tx
                    .exec_first(
                        format!(
                            "SELECT COUNT(*) FROM ripple_group_messages m JOIN ripple_group_periods p ON p.group_id=m.group_id
                        AND p.first_id<=m.message_id AND (p.until_id IS NULL OR m.message_id<p.until_id)
                     WHERE m.group_id=? AND p.user_id=? AND m.sender_id<>? AND message_id IN ({slots})"
                        ),
                        params,
                    )
                    .map_err(unavailable)?;
                if allowed != Some(ids.len() as u64) {
                    return Err(ErrorCode::PermissionDenied);
                }
                let mut params = vec![mysql::Value::from(id), uid.into()];
                params.extend(ids.iter().copied().map(mysql::Value::from));
                let mut times: HashMap<i64, i64> = tx
                    .exec::<(i64, i64), _, _>(format!("SELECT message_id,read_ms FROM ripple_group_reads WHERE group_id=? AND user_id=? AND message_id IN ({slots})"), params)
                    .map_err(unavailable)?
                    .into_iter()
                    .collect();
                let mut values = Vec::<mysql::Value>::new();
                for &n in ids {
                    if let std::collections::hash_map::Entry::Vacant(v) = times.entry(n) {
                        v.insert(now);
                        values.extend([id.into(), n.into(), uid.into(), now.into()]);
                    }
                }
                if !values.is_empty() {
                    changed = true;
                    tx.exec_drop(
                        format!(
                            "INSERT INTO ripple_group_reads VALUES {}",
                            vec!["(?,?,?,?)"; values.len() / 4].join(",")
                        ),
                        values,
                    )
                    .map_err(unavailable)?;
                }
                times
            }
        };
        Ok((
            ids.iter()
                .map(|&n| pb::Receipt {
                    key: Some(pb::MessageKey {
                        conversation_id: id.into(),
                        message_id: n,
                    }),
                    user_id: uid,
                    read_at: Some(times[&n]),
                    delivered_at: Some(times[&n]),
                })
                .collect(),
            changed,
        ))
    }
}

impl Period {
    fn covers(&self, user: i32, n: i64) -> bool {
        self.member.user == user && self.first <= n && self.until.is_none_or(|end| n < end)
    }
}
