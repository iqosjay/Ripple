//! Account-scoped approvals for rewrapping individual message keys.
mod batches;

use super::change_events::ChangeEvents;
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::database::{connection, unavailable},
    session::Identity,
};
use mysql::{prelude::Queryable, Pool, TxOpts};
use ripple_wire::rl::{self, ErrorCode, Request, Response};

type Result<T> = std::result::Result<T, ErrorCode>;
const PENDING: i32 = 1;
const SENDING: i32 = 2;
const DONE: i32 = 3;
const DECLINED: i32 = 4;
const EXPIRED: i32 = 5;
const APPROVAL_MS: i64 = 10 * 60 * 1000;
const TRANSFER_MS: i64 = 60 * 60 * 1000;

pub(super) fn handles(input: &Request) -> bool {
    matches!(
        input,
        Request::SecurityCenter(_)
            | Request::RequestHistory(_)
            | Request::ReviewHistory(_)
            | Request::HistoryBatch(_)
            | Request::SubmitHistory(_)
            | Request::HistoryGrants(_)
    )
}

struct Login {
    platform: i32,
    session: Vec<u8>,
    key: Vec<u8>,
    login_ms: i64,
    expires: i64,
}

struct Account<'a> {
    user: i32,
    current: &'a Login,
    devices: &'a [Login],
    now: i64,
}

impl Account<'_> {
    fn load(&self, tx: &mut impl Queryable) -> Result<rl::SecurityCenter> {
        let devices = self
            .devices
            .iter()
            .map(|d| rl::SecurityDevice {
                platform: d.platform,
                public_key: d.key.clone(),
                login_ms: d.login_ms,
            })
            .collect();
        type TicketRow = (
            Vec<u8>,
            i32,
            i32,
            Vec<u8>,
            Vec<u8>,
            i64,
            i64,
            i32,
            i64,
            Vec<u8>,
            Vec<u8>,
        );
        let sql = "SELECT ticket,source,target,source_key,target_key,created_ms,expires_ms,state,sent,
                          source_session,target_session
                   FROM ripple_history_transfers WHERE user_id=? AND (source_session=? OR target_session=?)
                   ORDER BY (state IN (1,2) AND expires_ms>?) DESC,created_ms DESC LIMIT 48";
        let tickets = tx
            .exec_map(
                sql,
                (
                    self.user,
                    &self.current.session,
                    &self.current.session,
                    self.now,
                ),
                |(
                    ticket,
                    source,
                    target,
                    source_key,
                    target_key,
                    created_ms,
                    expires_ms,
                    state,
                    count,
                    from_session,
                    to_session,
                ): TicketRow| {
                    let active = self
                        .devices
                        .iter()
                        .any(|d| d.session == from_session && d.key == source_key)
                        && self
                            .devices
                            .iter()
                            .any(|d| d.session == to_session && d.key == target_key);
                    let expired =
                        matches!(state, PENDING | SENDING) && (expires_ms <= self.now || !active);
                    rl::HistoryTicket {
                        ticket,
                        source,
                        target,
                        source_key,
                        target_key,
                        created_ms,
                        expires_ms,
                        state: if expired { EXPIRED } else { state },
                        count,
                    }
                },
            )
            .map_err(unavailable)?;
        Ok(rl::SecurityCenter { devices, tickets })
    }

    fn start(&self, tx: &mut impl Queryable, input: rl::RequestHistoryRequest) -> Result<()> {
        if !valid_id(&input.ticket) || input.source_key == self.current.key {
            return Err(ErrorCode::InvalidArgument);
        }
        let source = self
            .devices
            .iter()
            .find(|d| d.key == input.source_key)
            .ok_or(ErrorCode::PermissionDenied)?;
        let lookup = "SELECT source_session,target_session FROM ripple_history_transfers
                      WHERE user_id=? AND ticket=?";
        let existing: Option<(Vec<u8>, Vec<u8>)> = tx
            .exec_first(lookup, (self.user, &input.ticket))
            .map_err(unavailable)?;
        if let Some((a, b)) = existing {
            return if a == source.session && b == self.current.session {
                Ok(())
            } else {
                Err(ErrorCode::Conflict)
            };
        }
        let attempts: i64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM ripple_history_transfers WHERE user_id=? AND created_ms>?",
                (self.user, self.now - APPROVAL_MS),
            )
            .map_err(unavailable)?
            .unwrap_or(0);
        if attempts >= 20 {
            return Err(ErrorCode::RateLimited);
        }
        let active: Option<i32> = tx
            .exec_first(
                "SELECT 1 FROM ripple_history_transfers WHERE user_id=? AND target_session=?
             AND source_session=? AND state IN(1,2) AND expires_ms>? LIMIT 1",
                (self.user, &self.current.session, &source.session, self.now),
            )
            .map_err(unavailable)?;
        if active.is_some() {
            return Err(ErrorCode::Conflict);
        }
        let end: i64 = tx
            .exec_first(
                "SELECT COALESCE(MAX(sync_seq),0) FROM ripple_message_copies WHERE user_id=?",
                (self.user,),
            )
            .map_err(unavailable)?
            .unwrap_or(0);
        tx.exec_drop(
            "DELETE FROM ripple_history_transfers WHERE user_id=? AND expires_ms<?",
            (self.user, self.now - 30 * 86400000),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "INSERT INTO ripple_history_transfers
             (user_id,ticket,source,target,source_session,target_session,source_key,target_key,
              created_ms,expires_ms,state,through_seq) VALUES (?,?,?,?,?,?,?,?,?,?,1,?)",
            (
                self.user,
                &input.ticket,
                source.platform,
                self.current.platform,
                &source.session,
                &self.current.session,
                &source.key,
                &self.current.key,
                self.now,
                self.now + APPROVAL_MS,
                end,
            ),
        )
        .map_err(unavailable)
    }

    fn ticket(&self, tx: &mut impl Queryable, id: &[u8]) -> Result<rl::HistoryTicket> {
        self.load(tx)?
            .tickets
            .into_iter()
            .find(|t| t.ticket == id)
            .ok_or(ErrorCode::PermissionDenied)
    }

    fn review(&self, tx: &mut impl Queryable, input: rl::ReviewHistoryRequest) -> Result<()> {
        let item = self.ticket(tx, &input.ticket)?;
        if input.approve && item.source_key != self.current.key {
            return Err(ErrorCode::PermissionDenied);
        }
        let next = if input.approve { SENDING } else { DECLINED };
        if item.state == next {
            return Ok(());
        }
        if !matches!(item.state, PENDING | SENDING) {
            return Err(ErrorCode::Conflict);
        }
        tx.exec_drop(
            "UPDATE ripple_history_transfers SET state=?,expires_ms=? WHERE user_id=? AND ticket=?",
            (
                next,
                if input.approve {
                    self.now + TRANSFER_MS
                } else {
                    self.now
                },
                self.user,
                item.ticket,
            ),
        )
        .map_err(unavailable)
    }
}

pub(super) fn request(
    pool: &Pool,
    caller: &Identity,
    input: Request,
    events: &ChangeEvents,
) -> Result<Response> {
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    let user = caller.key.user_id;
    // Login replacement, logout and revocation must not race a ticket decision.
    let write = matches!(
        input,
        Request::RequestHistory(_) | Request::ReviewHistory(_) | Request::SubmitHistory(_)
    );
    let lock = if write { "FOR UPDATE" } else { "FOR SHARE" };
    let sql = format!("SELECT platform,session_id,public_key,login_ms,expires_ms FROM ripple_sessions
             WHERE user_id=? AND public_key IS NOT NULL AND refresh_expires_ms>? ORDER BY platform {lock}");
    let devices = tx
        .exec_map(
            sql,
            (user, unix_millis()),
            |(platform, session, key, login_ms, expires)| Login {
                platform,
                session,
                key,
                login_ms,
                expires,
            },
        )
        .map_err(unavailable)?;
    let now = unix_millis();
    let current = devices
        .iter()
        .find(|d| d.session == caller.session_id && d.platform == caller.key.platform)
        .ok_or(ErrorCode::SessionReplaced)?;
    if current.expires <= now {
        return Err(ErrorCode::Unauthenticated);
    }
    let account = Account {
        user,
        current,
        devices: &devices,
        now,
    };
    let mut notify = write;
    let output = match input {
        Request::SecurityCenter(_) => Response::SecurityCenter(rl::SecurityCenterResponse {
            center: Some(account.load(&mut tx)?),
        }),
        Request::RequestHistory(input) => {
            account.start(&mut tx, input)?;
            Response::RequestHistory(rl::RequestHistoryResponse {
                center: Some(account.load(&mut tx)?),
            })
        }
        Request::ReviewHistory(input) => {
            account.review(&mut tx, input)?;
            Response::ReviewHistory(rl::ReviewHistoryResponse {
                center: Some(account.load(&mut tx)?),
            })
        }
        Request::HistoryBatch(input) => {
            Response::HistoryBatch(account.batch(&mut tx, &input.ticket)?)
        }
        Request::SubmitHistory(input) => {
            notify = account.submit(&mut tx, input)?;
            Response::SubmitHistory(rl::SubmitHistoryResponse {
                center: Some(account.load(&mut tx)?),
            })
        }
        Request::HistoryGrants(input) => Response::HistoryGrants(rl::HistoryGrantsResponse {
            grants: account.grants(&mut tx, &input.keys)?,
        }),
        _ => return Err(ErrorCode::UnsupportedMethod),
    };
    tx.commit().map_err(unavailable)?;
    if notify {
        events.publish(&[user]);
    }
    Ok(output)
}
