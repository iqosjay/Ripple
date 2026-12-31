//! Persist only revision hints. Resolve the audience from current relationships after commit.
use super::database::{connection, unavailable};
use crate::{
    common::clock::unix_millis,
    repository::mysql_messages::MysqlMessages,
    service::conversation_service::PrivateChat,
    session::{DurableSessions, Identity},
};
use mysql::{prelude::Queryable, Pool, Transaction};
use ripple_wire::rl::{self, ErrorCode, Request};

type Result<T> = std::result::Result<T, ErrorCode>;
type OutboxRow = (i64, Option<i32>, Option<i64>, Option<i32>);
const BATCH: usize = 32;

pub(crate) fn invalidate(tx: &mut Transaction<'_>, viewers: &[i32]) -> Result<()> {
    // All writers lock the affected accounts in the same order, including overlapping groups.
    let mut ids = viewers.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(());
    }
    let rows = vec!["(?,1)"; ids.len()].join(",");
    tx.exec_drop(
        format!(
            "INSERT INTO ripple_profile_access(viewer_id,generation) VALUES {rows}
             ON DUPLICATE KEY UPDATE generation=generation+1"
        ),
        ids.clone(),
    )
    .map_err(unavailable)?;
    let rows = vec!["(?)"; ids.len()].join(",");
    tx.exec_drop(
        format!("INSERT INTO ripple_profile_outbox(viewer_id) VALUES {rows}"),
        ids,
    )
    .map_err(unavailable)
}

// Pending contacts can see each other in the request list. Exact public searches do
// not confer a subscription. Active pairs and current membership define the audience.
const AUDIENCE: &str = "SELECT ? AS viewer_id, 1 AS inbox, 0 AS groups_changed
     UNION ALL
     SELECT IF(applicant_id=?,target_id,applicant_id),1,0 FROM ripple_contacts
     WHERE (applicant_id=? OR target_id=?) AND active_pair=1
     UNION ALL
     SELECT b.user_id,0,1 FROM ripple_group_periods a
     JOIN ripple_group_periods b ON a.group_id=b.group_id
     JOIN ripple_groups g ON g.group_id=a.group_id
     WHERE a.user_id=? AND a.until_id IS NULL AND b.until_id IS NULL
       AND NOT g.dissolved AND g.realm=2";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Notice {
    Revision(rl::ProfileChanged),
    Access,
}

pub(crate) struct Target {
    pub(crate) viewer: i32,
    pub(crate) session_id: Vec<u8>,
    pub(crate) inbox: bool,
    pub(crate) groups: bool,
}

fn revision_targets(conn: &mut impl Queryable, subject: i32) -> Result<Vec<Target>> {
    conn.exec_map(
        format!(
            "SELECT s.user_id,s.session_id,MAX(a.inbox),MAX(a.groups_changed)
             FROM ({AUDIENCE}) a JOIN ripple_sessions s ON s.user_id=a.viewer_id
             WHERE s.expires_ms>? GROUP BY s.user_id,s.session_id"
        ),
        (subject, subject, subject, subject, subject, unix_millis()),
        |(viewer, session_id, inbox, groups)| Target {
            viewer,
            session_id,
            inbox,
            groups,
        },
    )
    .map_err(unavailable)
}

fn access_targets(conn: &mut impl Queryable, viewer: i32) -> Result<Vec<Target>> {
    conn.exec_map(
        "SELECT session_id FROM ripple_sessions WHERE user_id=? AND expires_ms>?",
        (viewer, unix_millis()),
        |session_id| Target {
            viewer,
            session_id,
            inbox: false,
            groups: false,
        },
    )
    .map_err(unavailable)
}

pub(crate) fn drain(pool: &Pool, mut deliver: impl FnMut(Notice, Vec<Target>)) -> Result<bool> {
    let mut conn = connection(pool)?;
    let pending: Vec<OutboxRow> = conn
        .exec(
            "SELECT event_id,subject_id,revision,viewer_id FROM ripple_profile_outbox
             ORDER BY event_id LIMIT ?",
            (BATCH,),
        )
        .map_err(unavailable)?;
    let more = pending.len() == BATCH;
    for (event_id, subject, revision, viewer) in pending {
        let (notice, targets) = match (subject, revision, viewer) {
            (Some(user_id), Some(revision), None) => (
                Notice::Revision(rl::ProfileChanged { user_id, revision }),
                revision_targets(&mut conn, user_id)?,
            ),
            (None, None, Some(viewer)) => (Notice::Access, access_targets(&mut conn, viewer)?),
            _ => return Err(ErrorCode::Internal),
        };
        deliver(notice, targets);
        // A failed acknowledgement leaves the record for retry. Multiple hints are harmless.
        conn.exec_drop(
            "DELETE FROM ripple_profile_outbox WHERE event_id=?",
            (event_id,),
        )
        .map_err(unavailable)?;
    }
    Ok(more)
}

fn generation(conn: &mut impl Queryable, viewer: i32) -> Result<i64> {
    Ok(conn
        .exec_first(
            "SELECT generation FROM ripple_profile_access WHERE viewer_id=?",
            (viewer,),
        )
        .map_err(unavailable)?
        .unwrap_or_default())
}

// Restrict the write-time check to one pair. Expanding the subject's entire
// roster once per connection would make delivery quadratic for large audiences.
fn still_subscribed(conn: &mut impl Queryable, viewer: i32, subject: i32) -> Result<bool> {
    if viewer == subject {
        return Ok(true);
    }
    conn.exec_first(
        "SELECT EXISTS (
             SELECT 1 FROM ripple_contacts WHERE low_user=? AND high_user=? AND active_pair=1
         ) OR EXISTS (
             SELECT 1 FROM ripple_group_periods a
             JOIN ripple_group_periods b ON b.group_id=a.group_id AND b.active_user=?
             JOIN ripple_groups g ON g.group_id=a.group_id AND NOT g.dissolved AND g.realm=2
             WHERE a.user_id=? AND a.until_id IS NULL
         )",
        (viewer.min(subject), viewer.max(subject), viewer, subject),
    )
    .map_err(unavailable)?
    .ok_or(ErrorCode::Internal)
}

#[derive(Clone)]
pub(crate) enum Scope {
    Session,
    Updates(Vec<i64>),
    Friend(i32),
    Audience(i32),
    List {
        generation: i64,
        group: Option<i32>,
        owner_only: bool,
    },
    Avatar {
        subject: i32,
        file: Vec<u8>,
    },
}

impl Scope {
    pub(crate) fn updates(page: &rl::GetUpdatesResponse) -> Self {
        use rl::sync_event::Update;
        Self::Updates(
            page.events
                .iter()
                .filter_map(|event| match event.update.as_ref() {
                    Some(Update::Message(_) | Update::Receipt(_)) => Some(event.sync_seq),
                    _ => None,
                })
                .collect(),
        )
    }

    pub(crate) fn capture(pool: &Pool, viewer: i32, request: &Request) -> Result<Option<Self>> {
        let group = match request {
            Request::ListMembers(input) => Some(input.group_id),
            Request::ListJoinApplications(input) => Some(input.group_id),
            Request::ListContacts(_) => None,
            Request::DownloadChunk(input) => {
                return Ok(match input.source {
                    Some(rl::download_chunk_request::Source::UserId(subject)) => {
                        Some(Self::Avatar {
                            subject,
                            file: input.file_id.clone(),
                        })
                    }
                    _ => None,
                })
            }
            _ => return Ok(None),
        };
        Ok(Some(Self::List {
            generation: generation(&mut connection(pool)?, viewer)?,
            group,
            owner_only: matches!(request, Request::ListJoinApplications(_)),
        }))
    }

    pub(crate) fn verify(&self, pool: &Pool, identity: &Identity) -> Result<()> {
        let mut conn = connection(pool)?;
        let viewer = identity.key.user_id;
        let allowed = match self {
            Self::Session => true,
            Self::Updates(sequences) => {
                if !MysqlMessages::updates_visible(&mut conn, viewer, sequences)? {
                    // The next read of this cursor will resolve to tombstones or suppressed slots.
                    return Err(ErrorCode::Unavailable);
                }
                true
            }
            Self::Friend(id) => {
                let chat =
                    PrivateChat::new([viewer, *id]).map_err(|_| ErrorCode::PermissionDenied)?;
                MysqlMessages::friends(pool.clone(), chat).authorize(&mut conn)?;
                true
            }
            Self::Audience(id) => still_subscribed(&mut conn, viewer, *id)?,
            Self::Avatar { subject, file } => {
                super::profile_repository::get(&mut conn, *subject)?.avatar_file_id == *file
            }
            Self::List {
                generation: before,
                group,
                owner_only,
            } => {
                let member = if let Some(id) = group {
                    conn.exec_first::<i32, _, _>(
                        "SELECT 1 FROM ripple_group_periods p
                         JOIN ripple_groups g ON p.group_id=g.group_id
                         WHERE p.group_id=? AND p.active_user=? AND NOT g.dissolved
                           AND g.realm=2 AND (?=0 OR g.owner_id=?)",
                        (id, viewer, *owner_only, viewer),
                    )
                    .map_err(unavailable)?
                    .is_some()
                } else {
                    true
                };
                member && generation(&mut conn, viewer)? == *before
            }
        };
        DurableSessions::verify_session(&mut conn, identity)?;
        allowed.then_some(()).ok_or(ErrorCode::PermissionDenied)
    }
}
