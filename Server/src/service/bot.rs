//! Only an explicit command in the dedicated private chat may reach a model.
use super::change_events::ChangeEvents;
use crate::repository::mysql_messages::Job;
use mysql::Pool;
use ripple_wire::{
    message_text::{self, MAX_TEXT_BYTES},
    rl::{message_body::Content, ErrorCode, MessageBody, TextContent},
};
use std::time::Duration;
use tokio::{sync::Notify, task::spawn_blocking};

mod provider;
use provider::Provider;

pub(crate) const ID: i32 = 1;
pub(crate) const NAME: &str = "Ripple Bot";
const HELP: &str = "使用 /ai 问题 向智谱 GLM-4.7-Flash 提问。仅发送本条指令后的问题，不发送账号、聊天记录或附件。请勿包含隐私或敏感信息。其他消息仍原样返回。";
const DISABLED: &str = "服务器暂未启用 AI，问题未发送给智谱。";
const FAILED: &str = "AI 服务暂时不可用，请稍后重新提问。";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Echo,
    Immediate(&'static str),
    Question,
}

enum Delivery {
    Empty,
    Discarded,
    Published(i32),
}

pub(super) struct Bot {
    provider: Option<Provider>,
    ready: Notify,
}

pub(crate) fn text(value: &str) -> MessageBody {
    MessageBody {
        content: Some(Content::Text(TextContent {
            text: value.to_owned(),
            ..Default::default()
        })),
    }
}

pub(crate) fn question(input: &MessageBody) -> Option<&str> {
    let Content::Text(content) = input.content.as_ref()? else {
        return None;
    };
    let tail = content.text.strip_prefix("/ai")?;
    (tail.is_empty() || tail.starts_with([' ', '\n'])).then(|| tail.trim())
}

impl Bot {
    pub(super) fn load() -> Self {
        Self {
            provider: Provider::load(),
            ready: Notify::new(),
        }
    }

    pub(super) fn reply(&self, input: &MessageBody) -> Reply {
        match question(input) {
            None => Reply::Echo,
            Some("") => Reply::Immediate(HELP),
            Some(_) if self.provider.is_none() => Reply::Immediate(DISABLED),
            Some(_) => Reply::Question,
        }
    }

    pub(super) fn wake(&self) {
        self.ready.notify_one();
    }

    // A single consumer bounds concurrent provider calls. Database connections and
    // transaction locks are released before the blocking child process starts.
    pub(super) async fn run(&self, pool: &Pool, events: &ChangeEvents) {
        loop {
            let pool = pool.clone();
            let provider = self.provider.clone();
            let outcome = spawn_blocking(move || deliver(pool, provider)).await;
            match outcome {
                Ok(Ok(Delivery::Published(uid))) => events.publish(&[uid]),
                Ok(Ok(Delivery::Discarded)) => {}
                Ok(Ok(Delivery::Empty)) if self.provider.is_none() => self.ready.notified().await,
                Ok(Ok(Delivery::Empty)) => {
                    // A lost commit acknowledgement may leave durable work without a wake-up.
                    let _ =
                        tokio::time::timeout(Duration::from_secs(15), self.ready.notified()).await;
                }
                // An ambiguous commit is resolved by re-reading the durable slot, never by re-sending.
                _ => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    }
}

fn deliver(pool: Pool, provider: Option<Provider>) -> Result<Delivery, ErrorCode> {
    let Some(mut job) = Job::claim(pool)? else {
        return Ok(Delivery::Empty);
    };
    let reply = match (job.prompt.take(), provider) {
        (None, _) => text("问题已过期或处理被中断，请重新提问。"),
        (Some(_), None) => text(DISABLED),
        (Some(prompt), Some(provider)) => match provider.ask(&prompt) {
            Ok(answer) => answer_body(&answer),
            Err(provider::Failure::Busy) => text("AI 请求受限，请稍后再试。"),
            Err(provider::Failure::Timeout) => text("AI 回复超时，请稍后重新提问。"),
            Err(provider::Failure::Other) => text(FAILED),
        },
    };
    Ok(job
        .finish(reply)?
        .map_or(Delivery::Discarded, Delivery::Published))
}

fn answer_body(answer: &str) -> MessageBody {
    let answer = answer.trim();
    let labeled = format!("【AI · 智谱】\n{answer}");
    if answer.is_empty() || !message_text::valid(&labeled, MAX_TEXT_BYTES) {
        return text(FAILED);
    }
    text(&labeled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_private_questions_opt_in() {
        let bot = Bot {
            provider: None,
            ready: Notify::new(),
        };
        for value in [
            "🌊\n涟音",
            " /ai test",
            "quoted /ai question",
            "/air",
            "/AI test",
            "/ai:foo",
        ] {
            assert_eq!(bot.reply(&text(value)), Reply::Echo);
        }
        for value in ["/ai", "/ai   ", "/ai\n"] {
            assert_eq!(bot.reply(&text(value)), Reply::Immediate(HELP));
        }
        assert_eq!(question(&text("/ai  test\n🌊 ")), Some("test\n🌊"));
        assert_eq!(bot.reply(&text("/ai test")), Reply::Immediate(DISABLED));
    }

    #[test]
    fn model_answers_are_labeled_and_validated() {
        assert_eq!(answer_body("🌊"), text("【AI · 智谱】\n🌊"));
        for bad in ["  ", "q\0a", &"🌊".repeat(1024)] {
            assert_eq!(answer_body(bad), text(FAILED));
        }
    }
}
