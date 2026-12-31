//! Durable private-chat submissions and per-login account event checkpoints.
mod store;
#[cfg(test)]
mod tests;
use crate::{
    chat::check,
    classify, conversation, ensure,
    rl::{self, sync_event::Update, SendState},
    valid_chat_message, valid_uuid, AsyncClient, Client, Input, Output, Result, Status,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};
pub(crate) use store::Store;
use tokio::io::{AsyncRead, AsyncWrite};

#[derive(Clone)]
pub struct DeliveryRecord {
    pub operation: Vec<u8>,
    pub body: rl::MessageBody,
    pub created_at: i64,
    pub message_id: i64,
    pub state: SendState,
    pub failure: i32,
    pub deleted: bool,
}

fn peer(viewer: i32, room: i64) -> Result<i32> {
    let low = room as i32;
    let other = if low == viewer {
        (room >> 32) as i32
    } else {
        low
    };
    check(room > 0 && conversation(viewer, other) == room)?;
    Ok(other)
}

fn validate(viewer: i32, after: i64, page: &rl::GetUpdatesResponse) -> Result<()> {
    check(page.events.len() <= 64 && (!page.events.is_empty() || !page.has_more))?;
    let mut seq = after;
    for event in &page.events {
        seq = seq.checked_add(1).ok_or(Status::Protocol)?;
        check(event.sync_seq == seq)?;
        match event.update.as_ref().ok_or(Status::Protocol)? {
            Update::Message(m) => {
                let k = m.key.ok_or(Status::Protocol)?;
                peer(viewer, k.conversation_id)?;
                check(valid_chat_message(m, viewer, k.conversation_id, true))?;
            }
            Update::Receipt(change) => {
                let receipt = change.receipt.ok_or(Status::Protocol)?;
                let k = receipt.key.ok_or(Status::Protocol)?;
                let other = peer(viewer, k.conversation_id)?;
                check(
                    k.message_id > 0
                        && receipt.delivered_at.is_none_or(|v| v > 0)
                        && receipt.read_at.is_none_or(|v| v > 0)
                        && match change.author_summary {
                            Some(s) => {
                                receipt.user_id == other
                                    && s.recipients == 1
                                    && s.delivered <= 1
                                    && s.read <= s.delivered
                            }
                            None => receipt.user_id == viewer,
                        },
                )?;
            }
            Update::Deleted(d) => {
                peer(viewer, d.conversation_id)?;
                check(!d.message_ids.is_empty() && d.message_ids.iter().all(|i| *i > 0))?;
            }
            Update::Suppressed(_) => {}
            _ => return Err(Status::Protocol),
        }
    }
    check(page.through_seq == seq)
}

impl store::Saved {
    fn reply(&self) -> rl::SendMessageResponse {
        rl::SendMessageResponse {
            key: (self.id > 0).then_some(rl::MessageKey {
                conversation_id: self.wire.conversation_id,
                message_id: self.id,
            }),
            client_message_id: self.wire.client_message_id.clone(),
            state: self.state as i32,
            created_at: if self.id > 0 { self.time } else { 0 },
            failure: self.failure,
        }
    }
}

fn response(v: rl::SendMessageResponse) -> Output {
    if v.state() == SendState::Failed {
        Output::Error(rl::Error {
            code: v.failure,
            ..Default::default()
        })
    } else {
        Output::SendMessage(v)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    pub fn configure_delivery(&mut self, directory: &Path) -> Result<()> {
        self.delivery = Some(Store::new(
            directory,
            &self.endpoint,
            self.id,
            self.session_id(),
            self.device_secret(),
        )?);
        Ok(())
    }

    fn store(&self) -> Result<&Store> {
        self.delivery.as_ref().ok_or(Status::Invalid)
    }

    pub fn delivery_rooms(&self) -> Result<Vec<i32>> {
        self.store()?.rooms()
    }
    pub fn deleted_messages(&self, room: i32) -> Result<Vec<i64>> {
        self.store()?.deleted(conversation(self.id, room))
    }
    pub fn delivery_records(&self, room: i32) -> Result<Vec<DeliveryRecord>> {
        let store = self.store()?;
        let mut rows = store.records(conversation(self.id, room))?;
        if store.more {
            // A later page can still withdraw a row restored at startup.
            rows.retain(|entry| entry.deleted || entry.state == SendState::Failed);
        }
        Ok(rows)
    }
    pub fn acknowledge_delivery(&self, op: &[u8]) -> Result<()> {
        ensure(valid_uuid(op))?;
        self.store()?.acknowledge(op)
    }

    fn save_result(&mut self, room: i64, op: &[u8], v: &rl::SendMessageResponse) -> Result<()> {
        check(
            v.client_message_id == op
                && match v.state() {
                    SendState::Failed => {
                        v.key.is_none()
                            && v.created_at == 0
                            && v.failure() != rl::ErrorCode::Unspecified
                    }
                    _ => crate::chat::send_result(v, room) && v.failure == 0,
                },
        )?;
        if self.store()?.record(v)? {
            self.link.inbox = true;
        }
        Ok(())
    }

    pub(super) async fn submit_saved(&mut self, saved: store::Saved) -> Result<Output> {
        if saved.state != SendState::Unspecified {
            return Ok(response(saved.reply()));
        }
        let room = saved.wire.conversation_id;
        let op = saved.wire.client_message_id.clone();
        match self.transport_request(Input::SendMessage(saved.wire)).await {
            Ok(Output::SendMessage(v)) => {
                self.save_result(room, &op, &v)?;
                Ok(response(v))
            }
            Ok(Output::Error(e)) => {
                let status = classify(&e);
                if status == Status::Rejected {
                    return Ok(Output::Error(e));
                }
                if e.retryable || matches!(status, Status::Unavailable | Status::RateLimited) {
                    self.delivery.as_mut().ok_or(Status::Invalid)?.next_check = Instant::now()
                        + Duration::from_millis(u64::from(e.retry_after_ms).clamp(1000, 60000));
                    return Err(Status::Pending);
                }
                self.save_result(
                    room,
                    &op,
                    &rl::SendMessageResponse {
                        state: SendState::Failed as i32,
                        client_message_id: op.clone(),
                        failure: e.code,
                        ..Default::default()
                    },
                )?;
                Ok(Output::Error(e))
            }
            Ok(_) => Err(Status::Protocol),
            Err(Status::Io | Status::Timeout | Status::Tls) => Err(Status::Pending),
            Err(e) => Err(e),
        }
    }

    async fn reconcile(&mut self) -> Result<()> {
        let store = self.delivery.as_mut().ok_or(Status::Invalid)?;
        if store.next_check > Instant::now() {
            return Ok(());
        }
        store.next_check = Instant::now() + Duration::from_secs(2);
        for op in store.pending()? {
            let saved = self.store()?.saved(&op)?;
            if matches!(saved.state, SendState::Failed | SendState::Sent) {
                continue;
            }
            let room = saved.wire.conversation_id;
            let query = Input::GetSendStatus(rl::GetSendStatusRequest {
                conversation_id: room,
                client_message_id: op.clone(),
            });
            let result = match self.transport_request(query).await? {
                Output::GetSendStatus(v) => v.result,
                Output::Error(e) => return Err(classify(&e)),
                _ => return Err(Status::Protocol),
            };
            if result.state() == SendState::NotFound {
                check(
                    result.client_message_id == op
                        && result.key.is_none()
                        && result.created_at == 0
                        && result.failure == 0,
                )?;
                // An acknowledged operation is durable. It cannot legitimately disappear.
                check(saved.state == SendState::Unspecified)?;
                match self.submit_saved(saved).await {
                    Ok(Output::Error(e)) if classify(&e) == Status::Rejected => {
                        return Err(Status::Rejected)
                    }
                    Err(Status::Pending) => break,
                    Err(status) => return Err(status),
                    _ => {}
                }
            } else {
                self.save_result(room, &op, &result)?;
            }
        }
        Ok(())
    }

    pub async fn poll_current(&mut self) -> Result<()> {
        ensure(self.id > 0)?;
        // Restrict one turn so a long offline interval cannot starve calls and UI commands.
        for _ in 0..4 {
            let after = self.store()?.cursor()?;
            let mut output = self
                .transport_request(Input::GetUpdates(rl::GetUpdatesRequest {
                    after_seq: after,
                    limit: 64,
                }))
                .await?;
            if let Output::Error(e) = output {
                if classify(&e) == Status::CursorExpired && after > 0 {
                    self.delivery
                        .as_mut()
                        .ok_or(Status::Invalid)?
                        .restart(after)?;
                    continue;
                }
                return Err(classify(&e));
            }
            let Output::GetUpdates(raw) = &output else {
                return Err(Status::Protocol);
            };
            let raw = raw.clone();
            self.load_grants(&output).await?;
            self.unprotect(&mut output)?;
            let Output::GetUpdates(page) = output else {
                return Err(Status::Protocol);
            };
            validate(self.id, after, &page)?;
            let store = self.delivery.as_mut().ok_or(Status::Invalid)?;
            if !page.events.is_empty() && !store.apply(after, &raw)? {
                continue;
            }
            self.link.inbox |= !page.events.is_empty();
            store.more = page.has_more;
            if !page.has_more {
                break;
            }
        }
        if self.store()?.more {
            self.link.inbox = true;
            return Ok(());
        }
        self.reconcile().await
    }
}

impl Client {
    pub fn configure_delivery(&mut self, directory: &Path) -> Result<()> {
        self.inner.configure_delivery(directory)
    }
    pub fn delivery_rooms(&self) -> Result<Vec<i32>> {
        self.inner.delivery_rooms()
    }
    pub fn delivery_records(&self, room: i32) -> Result<Vec<DeliveryRecord>> {
        self.inner.delivery_records(room)
    }
    pub fn deleted_messages(&self, room: i32) -> Result<Vec<i64>> {
        self.inner.deleted_messages(room)
    }
    pub fn acknowledge_delivery(&self, op: &[u8]) -> Result<()> {
        self.inner.acknowledge_delivery(op)
    }
    pub fn poll_current(&mut self) -> Result<()> {
        self.runtime.block_on(self.inner.poll_current())
    }
    pub fn await_current(&mut self, timeout_ms: i32) -> Result<()> {
        ensure(self.user_id() > 0 && timeout_ms >= 0)?;
        if self.inner.delivery.as_ref().is_some_and(|store| store.more) {
            return self.poll_current();
        }
        let timeout_ms = if self
            .inner
            .delivery
            .as_ref()
            .map(Store::waiting)
            .transpose()?
            .unwrap_or(false)
        {
            timeout_ms.min(2000)
        } else {
            timeout_ms
        };
        let timeout = self
            .runtime
            .block_on(self.inner.link.wait(timeout_ms as u64))?;
        if self.inner.delivery.is_some() && (timeout || self.inner.link.inbox) {
            self.poll_current()?;
        }
        Ok(())
    }
}
