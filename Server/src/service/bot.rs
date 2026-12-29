//! Bot commands stay local. Only text submitted after disclosure and consent may reach a model.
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
pub(crate) const NOTICE: &str = "开启 AI 后，你在这里发送的普通文字和最近最多 6 轮有效问答将发给智谱 GLM-4.7-Flash，用于连续对话。不会附带账号、附件或其他聊天记录。请勿输入敏感信息。\n发送 /agree 同意并开启，再发送问题。开启前的文字不会补发。/echo 内容 仅回声测试，/reset 清空上下文，/stop 关闭 AI。";
pub(crate) const ENABLED: &str = "AI 已开启，直接发送文字即可。智谱会收到本条文字和最近最多 6 轮问答。/echo 内容 仅回声测试，/reset 清空上下文，/stop 关闭 AI。";
pub(crate) const STOPPED: &str =
    "AI 已关闭，上下文已清空。已发送给智谱的内容无法撤回。发送 /agree 可重新开启。";
pub(crate) const RESET: &str = "已清空 AI 上下文。聊天记录仍会保留。";
const ECHO_HELP: &str = "发送 /echo 加空格和文字即可原样返回内容。该内容不会发送给智谱。";
const DISABLED: &str = "服务器暂未启用 AI。开启后需先发送 /agree 同意将普通文字和最近最多 6 轮问答发送给智谱。当前内容不会外发。可用 /echo 内容 测试回声。";
const FAILED: &str = "AI 服务暂时不可用，请稍后重新提问。";
const LABEL: &str = "【AI · 智谱】\n";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Echo,
    EchoText(String),
    Immediate(&'static str),
    Help,
    Agree,
    Stop,
    Reset,
    Question,
}

enum Delivery {
    Empty,
    Discarded(i32),
    Published(i32),
}

pub(super) struct Bot {
    pub(super) changes: ChangeEvents,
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

// Trim only for command recognition. Echo must preserve all bytes after its first delimiter.
fn route(input: &MessageBody, available: bool) -> Reply {
    let Some(Content::Text(value)) = input.content.as_ref() else {
        return Reply::Echo;
    };
    let command = value.text.trim_start();
    if let Some(payload) = command.strip_prefix("/echo") {
        if payload.trim().is_empty() {
            return Reply::Immediate(ECHO_HELP);
        }
        if let Some(rest) = payload.strip_prefix([' ', '\n']) {
            return Reply::EchoText(rest.to_owned());
        }
    }
    match command.trim_end() {
        "/stop" => Reply::Stop,
        "/reset" => Reply::Reset,
        _ if !available => Reply::Immediate(DISABLED),
        "/agree" => Reply::Agree,
        other if other.starts_with('/') => Reply::Help,
        _ => Reply::Question,
    }
}

// Revalidate stored text independently of the admission path.
pub(crate) fn question(body: &MessageBody) -> Option<&str> {
    match body.content.as_ref()? {
        Content::Text(value)
            if !value.text.trim_start().starts_with('/')
                && message_text::valid(&value.text, MAX_TEXT_BYTES) =>
        {
            Some(&value.text)
        }
        _ => None,
    }
}

pub(crate) fn answer(body: &MessageBody) -> Option<&str> {
    let Content::Text(value) = body.content.as_ref()? else {
        return None;
    };
    value
        .text
        .strip_prefix(LABEL)
        .filter(|answer| message_text::valid(answer, MAX_TEXT_BYTES))
}

impl Bot {
    pub(super) fn load() -> Self {
        Self {
            changes: ChangeEvents::default(),
            provider: Provider::load(),
            ready: Notify::new(),
        }
    }

    pub(super) fn reply(&self, input: &MessageBody) -> Reply {
        route(input, self.provider.is_some())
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
                Ok(Ok(Delivery::Published(uid))) => {
                    self.changes.publish(&[uid]);
                    events.publish(&[uid]);
                }
                Ok(Ok(Delivery::Discarded(uid))) => self.changes.publish(&[uid]),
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
            Err(provider::Failure::Busy) => text("智谱 AI 请求受限，请稍后再试。"),
            Err(provider::Failure::Overloaded) => text("智谱模型当前繁忙，请稍后重新提问。"),
            Err(provider::Failure::RateLimited) => text("智谱请求频率受限，请稍后重新提问。"),
            Err(provider::Failure::Quota) => text("智谱服务额度已达上限，请等额度恢复后再提问。"),
            Err(provider::Failure::Timeout) => text("AI 回复超时，请稍后重新提问。"),
            Err(provider::Failure::Other) => text(FAILED),
        },
    };
    let owner = job.owner();
    Ok(job
        .finish(reply)?
        .map_or(Delivery::Discarded(owner), Delivery::Published))
}

fn answer_body(answer: &str) -> MessageBody {
    let answer = answer.trim();
    let labeled = format!("{LABEL}{answer}");
    if answer.is_empty() || !message_text::valid(&labeled, MAX_TEXT_BYTES) {
        return text(FAILED);
    }
    text(&labeled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_disabled_mode_never_become_questions() {
        for input in [
            " /ai test",
            "/air",
            "/AI test",
            "/ai",
            "/echooo",
            "/agree test",
            "/stop now",
        ] {
            assert_eq!(route(&text(input), true), Reply::Help);
            assert_eq!(question(&text(input)), None);
        }
        for input in ["/echo", "/echo   ", "/echo\n"] {
            assert_eq!(route(&text(input), true), Reply::Immediate(ECHO_HELP));
        }
        for available in [false, true] {
            assert_eq!(
                route(&text(" /echo  test\n🌊 "), available),
                Reply::EchoText(" test\n🌊 ".into())
            );
            assert_eq!(
                route(&text("/echo\n/agree"), available),
                Reply::EchoText("/agree".into())
            );
            assert_eq!(route(&text("/stop"), available), Reply::Stop);
            assert_eq!(route(&text("/reset"), available), Reply::Reset);
        }
        assert_eq!(route(&text("/agree"), true), Reply::Agree);
        assert_eq!(route(&text("/agree"), false), Reply::Immediate(DISABLED));
        assert_eq!(route(&text("普通文字"), false), Reply::Immediate(DISABLED));
        assert_eq!(route(&text("🌊\n涟音"), true), Reply::Question);
        assert_eq!(question(&text("  ordinary ")), Some("  ordinary "));
    }

    #[test]
    fn model_answers_are_labeled_and_validated() {
        assert_eq!(answer_body("🌊"), text("【AI · 智谱】\n🌊"));
        for bad in ["  ", "q\0a", &"🌊".repeat(1024)] {
            assert_eq!(answer_body(bad), text(FAILED));
        }
    }
}
