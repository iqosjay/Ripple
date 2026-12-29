//! Both admission and delivery use the same contact and conversation locks as a normal send.
use super::*;
use crate::service::conversation_service::PrivateChat;
use mysql::Pool;

const COOLDOWN_MS: i64 = 12_000;
const MAX_PENDING: u64 = 8;
const MAX_WAIT_MS: i64 = 90_000;
const QUEUED: u8 = 0;
const CLAIMED: u8 = 1;
const DONE: u8 = 2;

type Result<T> = std::result::Result<T, ErrorCode>;

pub(crate) struct Job {
    store: MysqlMessages,
    uid: i32,
    id: i64,
    pub(crate) prompt: Option<String>,
}

impl MysqlMessages {
    pub(super) fn admit_question(
        &self,
        tx: &mut impl Queryable,
        uid: i32,
        id: i64,
        now: i64,
    ) -> Result<Option<rl::MessageBody>> {
        // Every bot send holds the bot's contact lock. No other admission can race the count.
        let previous: Option<(u8, i64)> = tx
            .exec_first(
                "SELECT state,submitted_ms FROM ripple_bot_jobs WHERE user_id=?",
                (uid,),
            )
            .map_err(unavailable)?;
        if let Some((state, submitted)) = previous {
            if state != DONE {
                return Ok(Some(bot::text("上一个问题还在处理中，请稍候。")));
            }
            if now < submitted.saturating_add(COOLDOWN_MS) {
                return Ok(Some(bot::text("每 12 秒可提问一次，请稍后再试。")));
            }
        }
        let count: u64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM ripple_bot_jobs WHERE state<>?",
                (DONE,),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?;
        if count >= MAX_PENDING {
            return Ok(Some(bot::text("当前提问较多，请稍后再试。")));
        }
        tx.exec_drop(
            "INSERT INTO ripple_bot_jobs (user_id,conversation_id,message_id,submitted_ms,state)
             VALUES (?,?,?,?,?) ON DUPLICATE KEY UPDATE message_id=?,submitted_ms=?,state=?",
            (uid, self.chat.id, id, now, QUEUED, id, now, QUEUED),
        )
        .map_err(unavailable)?;
        Ok(None)
    }

    pub(super) fn insert_reply(
        &self,
        tx: &mut impl Queryable,
        positions: &mut Positions,
        last: i64,
        body: &rl::MessageBody,
    ) -> Result<i64> {
        let next = last.checked_add(1).ok_or(ErrorCode::Unavailable)?;
        self.insert_message(
            tx,
            positions,
            bot::ID,
            next,
            uuid::Uuid::new_v4().as_bytes(),
            unix_millis(),
            &body.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
        )?;
        Ok(next)
    }
}

impl Job {
    // One delivery loop owns the database. If interrupted after claiming, never submit twice.
    pub(crate) fn claim(pool: Pool) -> Result<Option<Self>> {
        let mut conn = connection(&pool)?;
        let row: Option<(i32, i64, i64, u8)> = conn
            .exec_first(
                "SELECT user_id,message_id,submitted_ms,state FROM ripple_bot_jobs
             WHERE state<>? ORDER BY state DESC,submitted_ms,user_id LIMIT 1",
                (DONE,),
            )
            .map_err(unavailable)?;
        let Some((uid, id, submitted, state)) = row else {
            return Ok(None);
        };
        let chat = PrivateChat::new([uid, bot::ID]).map_err(|_| ErrorCode::Internal)?;
        let store = MysqlMessages::friends(pool, chat);
        let mut job = Self {
            store,
            uid,
            id,
            prompt: None,
        };
        if state == QUEUED {
            conn.exec_drop(
                "UPDATE ripple_bot_jobs SET state=? WHERE user_id=? AND message_id=? AND state=?",
                (CLAIMED, uid, id, QUEUED),
            )
            .map_err(unavailable)?;
            if conn.affected_rows() != 1 {
                return Ok(None);
            }
            drop(conn);
            if unix_millis() <= submitted.saturating_add(MAX_WAIT_MS) {
                match job.store.get(uid, id) {
                    Ok((record, body)) if record.author == uid => {
                        job.prompt = bot::question(&body)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                    }
                    Ok(_) | Err(ErrorCode::NotFound | ErrorCode::PermissionDenied) => {}
                    Err(code) => return Err(code),
                }
            }
        }
        Ok(Some(job))
    }

    pub(crate) fn finish(self, reply: rl::MessageBody) -> Result<Option<i32>> {
        let Self { store, uid, id, .. } = self;
        let mut conn = connection(&store.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let last = match store.lock(&mut tx) {
            Ok(last) => Some(last),
            Err(ErrorCode::PermissionDenied) => None,
            Err(code) => return Err(code),
        };
        tx.exec_drop(
            "UPDATE ripple_bot_jobs SET state=? WHERE user_id=? AND message_id=? AND state=?",
            (DONE, uid, id, CLAIMED),
        )
        .map_err(unavailable)?;
        if tx.affected_rows() != 1 {
            return Ok(None);
        }
        // A deletion, account access change or history clear while the provider ran cancels delivery.
        let visible: Option<u8> = tx
            .exec_first(
                "SELECT 1 FROM ripple_messages m JOIN ripple_message_copies c
               ON c.conversation_id=m.conversation_id AND c.message_id=m.message_id
             WHERE m.conversation_id=? AND m.message_id=? AND m.sender_id=? AND NOT m.body_erased
               AND c.user_id=? AND c.deleted_at_ms IS NULL",
                (store.chat.id, id, uid, uid),
            )
            .map_err(unavailable)?;
        let delivered = if let (Some(last), Some(1)) = (last, visible) {
            let mut positions = store.positions(&mut tx)?;
            let tail = store.insert_reply(&mut tx, &mut positions, last, &reply)?;
            tx.exec_drop(
                "UPDATE ripple_conversations SET last_message_id=? WHERE conversation_id=?",
                (tail, store.chat.id),
            )
            .map_err(unavailable)?;
            Some(uid)
        } else {
            None
        };
        tx.commit().map_err(unavailable)?;
        Ok(delivered)
    }
}
