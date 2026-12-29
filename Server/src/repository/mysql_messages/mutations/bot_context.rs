//! Only explicit, successful question and answer pairs may form a conversation.
use super::*;
use serde_json::json;

const MAX_TURNS: u64 = 6;
const MAX_BYTES: usize = 16_384;
type Result<T> = std::result::Result<T, ErrorCode>;

impl MysqlMessages {
    pub(super) fn handle_bot(
        &self,
        tx: &mut impl Queryable,
        uid: i32,
        id: i64,
        now: i64,
        command: Reply,
    ) -> Result<Option<rl::MessageBody>> {
        let settings: Option<(bool, i64)> = tx
            .exec_first(
                "SELECT enabled,refill_ms FROM ripple_bot_chats WHERE user_id=? FOR UPDATE",
                (uid,),
            )
            .map_err(unavailable)?;
        let Some((enabled, refill)) = settings else {
            // Even a first message containing /agree must receive the notice before activation.
            tx.exec_drop("INSERT INTO ripple_bot_chats(user_id) VALUES (?)", (uid,))
                .map_err(unavailable)?;
            return Ok(Some(bot::text(bot::NOTICE)));
        };
        let response = match command {
            Reply::Stop | Reply::Reset => {
                self.cancel_question(tx, uid)?;
                tx.exec_drop(
                    "DELETE FROM ripple_bot_turns WHERE conversation_id=?",
                    (self.chat.id,),
                )
                .map_err(unavailable)?;
                if command == Reply::Stop {
                    set_enabled(tx, uid, false)?;
                    bot::STOPPED
                } else {
                    bot::RESET
                }
            }
            Reply::Agree => {
                set_enabled(tx, uid, true)?;
                bot::ENABLED
            }
            Reply::Question if enabled => {
                return self.admit_question(tx, uid, id, now, refill);
            }
            Reply::Help if enabled => bot::ENABLED,
            Reply::Question | Reply::Help => bot::NOTICE,
            _ => return Err(ErrorCode::Internal),
        };
        Ok(Some(bot::text(response)))
    }

    // Recheck disclosure, current question and visible history under the same locks as /stop.
    pub(super) fn build_prompt(
        &self,
        tx: &mut impl Queryable,
        uid: i32,
        id: i64,
    ) -> Result<Option<String>> {
        let current: Option<Vec<u8>> = tx
            .exec_first(
                "SELECT m.body FROM ripple_messages m
             JOIN ripple_message_copies c USING (conversation_id,message_id)
             JOIN ripple_bot_chats b ON b.user_id=c.user_id AND b.enabled
             WHERE m.conversation_id=? AND m.message_id=? AND m.sender_id=?
               AND c.user_id=? AND c.deleted_at_ms IS NULL AND NOT m.body_erased",
                (self.chat.id, id, uid, uid),
            )
            .map_err(unavailable)?;
        let Some(body) = current else {
            return Ok(None);
        };
        let body = decode(&body)?;
        let Some(question) = bot::question(&body) else {
            return Ok(None);
        };
        let history: Vec<(Vec<u8>, Vec<u8>)> = tx.exec(
            "SELECT q.body,a.body FROM ripple_bot_turns t
             JOIN ripple_messages q ON q.conversation_id=t.conversation_id AND q.message_id=t.question_id
             JOIN ripple_messages a ON a.conversation_id=t.conversation_id AND a.message_id=t.answer_id
             JOIN ripple_message_copies qc ON qc.conversation_id=t.conversation_id AND qc.message_id=t.question_id
             JOIN ripple_message_copies ac ON ac.conversation_id=t.conversation_id AND ac.message_id=t.answer_id
             WHERE t.conversation_id=? AND t.answer_id<? AND q.sender_id=? AND a.sender_id=?
               AND qc.user_id=? AND ac.user_id=? AND qc.deleted_at_ms IS NULL AND ac.deleted_at_ms IS NULL
               AND NOT q.body_erased AND NOT a.body_erased
             ORDER BY t.question_id DESC LIMIT ?",
            (self.chat.id, id, uid, bot::ID, uid, uid, MAX_TURNS),
        ).map_err(unavailable)?;
        prompt(question, history).map(Some)
    }

    pub(super) fn remember_turn(
        &self,
        tx: &mut impl Queryable,
        question: i64,
        answer: i64,
    ) -> Result<()> {
        tx.exec_drop(
            "INSERT INTO ripple_bot_turns (conversation_id,question_id,answer_id) VALUES (?,?,?)",
            (self.chat.id, question, answer),
        )
        .map_err(unavailable)?;
        let oldest: Option<i64> = tx
            .exec_first(
                "SELECT question_id FROM ripple_bot_turns WHERE conversation_id=?
             ORDER BY question_id DESC LIMIT 1 OFFSET ?",
                (self.chat.id, MAX_TURNS),
            )
            .map_err(unavailable)?;
        if let Some(cutoff) = oldest {
            tx.exec_drop(
                "DELETE FROM ripple_bot_turns WHERE conversation_id=? AND question_id<=?",
                (self.chat.id, cutoff),
            )
            .map_err(unavailable)?;
        }
        Ok(())
    }
}

fn set_enabled(tx: &mut impl Queryable, uid: i32, enabled: bool) -> Result<()> {
    tx.exec_drop(
        "UPDATE ripple_bot_chats SET enabled=? WHERE user_id=?",
        (enabled, uid),
    )
    .map_err(unavailable)
}

fn decode(bytes: &[u8]) -> Result<rl::MessageBody> {
    rl::MessageBody::decode(bytes).map_err(|_| ErrorCode::Internal)
}

fn prompt(current: &str, history: Vec<(Vec<u8>, Vec<u8>)>) -> Result<String> {
    let mut used = current.len();
    let mut messages = vec![json!({"role":"user","content":current})];
    // Keep the most recent complete turns and never truncate the current question.
    for (request, response) in history.into_iter().take(MAX_TURNS as usize) {
        let request = decode(&request)?;
        let response = decode(&response)?;
        let (Some(user), Some(assistant)) = (bot::question(&request), bot::answer(&response))
        else {
            continue;
        };
        used += user.len() + assistant.len();
        if used > MAX_BYTES {
            break;
        }
        messages.push(json!({"role":"assistant","content":assistant}));
        messages.push(json!({"role":"user","content":user}));
    }
    messages.reverse();
    serde_json::to_string(&messages).map_err(|_| ErrorCode::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(input: &str, answer: &str) -> (Vec<u8>, Vec<u8>) {
        (
            bot::text(input).encode_to_vec().unwrap(),
            bot::text(&format!("【AI · 智谱】\n{answer}"))
                .encode_to_vec()
                .unwrap(),
        )
    }

    #[test]
    fn longest_whole_recent_suffix_fits_utf8_budget() {
        let mut history = vec![turn("/echo private", "ignored"), turn("two", "reply")];
        let large = turn(&"🌊".repeat(1024), &"文".repeat(1300));
        history.extend([large.clone(), large]);
        let input = "x".repeat(4096);
        let json = prompt(&input, history).unwrap();
        let values: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(values.len(), 5);
        assert_eq!(values[2], json!({"role": "user", "content":"two"}));
        assert_eq!(values[3], json!({"role": "assistant", "content":"reply"}));
        assert_eq!(values[4], json!({"role": "user", "content":input}));
        assert!(!json.contains("private"));
    }

    #[test]
    fn only_six_complete_turns_are_sent() {
        let history = (1..=8)
            .rev()
            .map(|i| turn(&i.to_string(), "reply"))
            .collect();
        let json = prompt("now", history).unwrap();
        let values: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(values.len(), 13);
        assert_eq!(values[0]["content"], "3");
        assert_eq!(values[12]["content"], "now");
    }
}
