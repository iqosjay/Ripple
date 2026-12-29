//! Both admission and delivery use the same contact and conversation locks as a normal send.
use super::*;
use crate::service::conversation_service::PrivateChat;
use mysql::Pool;

const REFILL_MS: i64 = 12_000;
const CAPACITY: i64 = 5;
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
    pub(super) fn cancel_question(&self, tx: &mut impl Queryable, uid: i32) -> Result<()> {
        // A completion conditional on the old question ID cannot resurrect a reset conversation.
        tx.exec_drop(
            "UPDATE ripple_bot_jobs SET state=? WHERE user_id=? AND conversation_id=? AND state<>?",
            (DONE, uid, self.chat.id, DONE),
        )
        .map_err(unavailable)
    }

    pub(super) fn admit_question(
        &self,
        tx: &mut impl Queryable,
        uid: i32,
        id: i64,
        now: i64,
        refill: i64,
    ) -> Result<Option<rl::MessageBody>> {
        // Every bot send holds the bot's contact lock. No other admission can race the count.
        let previous: Option<u8> = tx
            .exec_first("SELECT state FROM ripple_bot_jobs WHERE user_id=?", (uid,))
            .map_err(unavailable)?;
        if previous.is_some_and(|state| state != DONE) {
            return Ok(Some(bot::text("上一个问题还在处理中，请稍候。")));
        }
        // Allow quick follow-ups while keeping the sustained request budget across logins.
        let next = refill.max(now).saturating_add(REFILL_MS);
        if next > now.saturating_add(CAPACITY * REFILL_MS) {
            return Ok(Some(bot::text(
                "提问过快，每 12 秒恢复一次额度，请稍后再试。",
            )));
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
            "UPDATE ripple_bot_chats SET refill_ms=? WHERE user_id=?",
            (next, uid),
        )
        .map_err(unavailable)?;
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
    // Allow the provider's 24 second deadline plus completion after the maximum queue wait.
    pub(crate) const THINKING_MS: i64 = MAX_WAIT_MS + 25_000;

    pub(crate) fn owner(&self) -> i32 {
        self.uid
    }

    // Never fetch the question text when resolving activity for another device.
    pub(crate) fn pending(pool: &Pool, uid: i32) -> Result<Option<(i64, i64)>> {
        let current: Option<(i64, i64)> = connection(pool)?
            .exec_first(
                "SELECT j.message_id,j.submitted_ms FROM ripple_bot_jobs j
             JOIN ripple_bot_chats b ON b.user_id=j.user_id AND b.enabled
             JOIN ripple_message_copies c ON c.conversation_id=j.conversation_id
                AND c.message_id=j.message_id AND c.user_id=j.user_id
             WHERE j.user_id=? AND j.state<>? AND c.deleted_at_ms IS NULL",
                (uid, DONE),
            )
            .map_err(unavailable)?;
        Ok(current.map(|(id, submitted)| (id, submitted.saturating_add(Self::THINKING_MS))))
    }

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
            let mut tx = conn
                .start_transaction(TxOpts::default())
                .map_err(unavailable)?;
            let allowed = match job.store.lock(&mut tx) {
                Ok(_) => true,
                Err(ErrorCode::PermissionDenied) => false,
                Err(code) => return Err(code),
            };
            tx.exec_drop(
                "UPDATE ripple_bot_jobs SET state=? WHERE user_id=? AND message_id=? AND state=?",
                (CLAIMED, uid, id, QUEUED),
            )
            .map_err(unavailable)?;
            if tx.affected_rows() != 1 {
                return Ok(None);
            }
            if allowed && unix_millis() <= submitted.saturating_add(MAX_WAIT_MS) {
                job.prompt = job.store.build_prompt(&mut tx, uid, id)?;
            }
            tx.commit().map_err(unavailable)?;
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
            // Only this trusted completion path can link an answer. Echoes never enter it.
            if bot::answer(&reply).is_some() {
                store.remember_turn(&mut tx, id, tail)?;
            }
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
