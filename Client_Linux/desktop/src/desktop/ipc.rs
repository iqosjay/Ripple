use super::*;
use std::{
    io::{self, BufRead, Read, Write},
    sync::mpsc,
};
use zeroize::{Zeroize, Zeroizing};

pub(super) fn emit(value: Value) {
    let mut out = io::stdout().lock();
    if serde_json::to_writer(&mut out, &value).is_err()
        || out.write_all(b"\n").and_then(|_| out.flush()).is_err()
    {
        std::process::exit(0);
    }
}

pub(super) fn auth(state: &str, reason: &str) {
    emit(json!({"event":"auth", "state":state, "error":reason}));
}

pub(super) fn error(status: Status) -> &'static str {
    match status {
        Status::Invalid => "输入无效，请检查后重试。",
        Status::InvalidCode => "验证码错误或已过期。",
        Status::Rejected => "请检查邮箱和密码，或重新登录。",
        Status::NotFound => "找不到对应的用户、群聊或消息。",
        Status::PermissionDenied => "无权执行这项操作。",
        Status::RateLimited => "操作太频繁，请稍后重试。",
        Status::Protocol | Status::Unsupported => "服务器暂不支持此客户端，请检查服务版本。",
        Status::Io | Status::Timeout | Status::Tls => "连接失败，请检查网络后重试。",
        _ => "暂时无法完成操作，请稍后重试。",
    }
}

pub(super) struct Request(pub Value, pub Instant);

impl Drop for Request {
    fn drop(&mut self) {
        for key in ["password", "code"] {
            if let Some(Value::String(value)) = self.0.get_mut(key) {
                value.zeroize();
            }
        }
    }
}

impl Request {
    pub fn op(&self) -> &str {
        self.0["op"].as_str().unwrap_or_default()
    }

    pub fn string(&self, key: &str) -> Result<&str> {
        self.0[key].as_str().ok_or(Status::Invalid)
    }

    pub fn int(&self, key: &str) -> Result<i32> {
        self.0[key]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| *n != i32::MIN)
            .ok_or(Status::Invalid)
    }

    pub fn id(&self) -> Result<i64> {
        self.0["id"]
            .as_i64()
            .filter(|n| *n > 0)
            .ok_or(Status::Invalid)
    }

    pub fn reply(&self, reply: Result<Value>) {
        let ok = reply.is_ok();
        let mut event = reply.unwrap_or_else(|status| json!({"error":error(status)}));
        event["event"] = json!("result");
        event["op"] = json!(self.op());
        event["seq"] = json!(self.0["seq"].as_u64());
        event["ok"] = json!(ok);
        emit(event);
    }
}

pub(super) fn reader(wake: Wake) -> Receiver<Request> {
    let (tx, rx) = mpsc::sync_channel(64);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Zeroizing::new(Vec::new());
            if input
                .by_ref()
                .take(128 * 1024)
                .read_until(b'\n', &mut line)
                .is_err()
                || line.last() != Some(&b'\n')
            {
                break;
            }
            let req = Request(
                serde_json::from_slice(&line).unwrap_or(Value::Null),
                Instant::now(),
            );
            let quit = req.op() == "quit";
            if tx.send(req).is_err() || quit {
                break;
            }
            if let Some(s) = wake.lock().unwrap().as_ref() {
                s.wake();
            }
        }
        drop(tx);
        if let Some(s) = wake.lock().unwrap().as_ref() {
            s.cancel_transfer();
        }
    });
    rx
}
