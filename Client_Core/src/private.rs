//! Apply private-chat protection at the shared RPC boundary, including CLI requests.
mod envelope;
pub(crate) mod history;
#[cfg(test)]
mod tests;

use crate::{
    classify, conversation, ensure, is_private_chat,
    media::valid_content,
    message_text,
    rl::{self, message_body::Content},
    AsyncClient, Client, Input, Output, Result, Status,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use envelope::Context;
use rl_runtime::Wire;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::Zeroizing;

const DRAFT_PREFIX: &str = "e2e1:";
const MAX_DRAFT_BYTES: usize = 16 * 1024;
const MAX_WIRE_DRAFT: usize = 24 * 1024;
const FILE_MATERIAL: usize = crate::media::MATERIAL_LEN;
const UNAVAILABLE: &str = "此设备没有这条消息的密钥";
const INVALID: &str = "消息未通过加密验证";

/// Local presentation metadata. No sender-controlled text is a status marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum MessageIssue {
    MissingKey = 1,
    Invalid = 2,
}

#[derive(Default)]
pub struct MessageIssues(BTreeMap<(i64, i64), MessageIssue>);

impl MessageIssues {
    pub fn get(&self, message: &rl::ChatMessage) -> Option<MessageIssue> {
        let k = message.key?;
        self.0.get(&(k.conversation_id, k.message_id)).copied()
    }
}

// Lookup is an RPC in its own right. Keep its typed errors so the CLI can refresh
// expired credentials and report an unavailable recipient without dropping TLS.
enum ProtectError {
    Local(Status),
    Remote(rl::Error),
}

impl From<Status> for ProtectError {
    fn from(status: Status) -> Self {
        Self::Local(status)
    }
}

type Protected<T> = std::result::Result<T, ProtectError>;

struct Pending {
    room: i64,
    operation: Vec<u8>,
    hash: [u8; 32],
    envelope: rl::SealedMessage,
}

#[derive(Default)]
pub(super) struct Device {
    issues: MessageIssues,
    secret: Zeroizing<Vec<u8>>,
    public: Vec<u8>,
    files: VecDeque<(Vec<u8>, Zeroizing<Vec<u8>>)>,
    pending: VecDeque<Pending>,
    grants: BTreeMap<(i64, i64), rl::HistoryGrant>,
    approved: Option<history::HistoryTicket>,
}

impl Device {
    fn install(&mut self, value: &[u8]) -> Result<()> {
        ensure(value.len() == 32 && value.iter().any(|&b| b != 0))?;
        ensure(self.secret.is_empty() || self.secret.as_slice() == value)?;
        self.public = envelope::public(value)?;
        self.secret = Zeroizing::new(value.to_vec());
        Ok(())
    }

    fn remember(&mut self, id: &[u8], material: Zeroizing<Vec<u8>>) {
        self.files.retain(|(key, _)| key != id);
        self.files.push_front((id.to_vec(), material));
        self.files.truncate(256);
    }

    fn file(&self, id: &[u8]) -> Option<&[u8]> {
        self.files
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, bytes)| bytes.as_slice())
    }

    fn open_body(&mut self, m: &rl::ChatMessage, id: i64) -> Result<rl::MessageBody> {
        let Some(Content::Sealed(envelope)) = m.body.as_ref().and_then(|b| b.content.as_ref())
        else {
            return Err(Status::Protocol);
        };
        let context = Context {
            room: id,
            author: m.sender_id,
            operation: Some(&m.client_message_id),
        };
        let key = m.key.ok_or(Status::Protocol)?;
        let grant = self.grants.get(&(id, key.message_id));
        let bytes = context.open_granted(&self.secret, &self.public, envelope, grant)?;
        let split = if envelope.file_id.is_empty() {
            0
        } else {
            FILE_MATERIAL
        };
        ensure(bytes.len() > split)?;
        let body = rl::MessageBody::decode(&bytes[split..]).map_err(|_| Status::Protocol)?;
        let id = attachment(&body)?;
        ensure(id == envelope.file_id)?;
        if split > 0 {
            self.remember(id, Zeroizing::new(bytes[..split].to_vec()));
        }
        Ok(body)
    }

    fn receive(&mut self, m: &mut rl::ChatMessage) -> Result<()> {
        let id = m.key.ok_or(Status::Protocol)?.conversation_id;
        // Call summaries are server-authored metadata. Never allow them inside user payloads.
        if let Some(Content::Call(c)) = m.body.as_ref().and_then(|body| body.content.as_ref()) {
            return if is_private_chat(id) && crate::validation::valid_call_record(m, c) {
                Ok(())
            } else {
                Err(Status::Protocol)
            };
        }
        if is_private_chat(id) {
            let body = match self.open_body(m, id) {
                Ok(body) => body,
                Err(error) => {
                    let (issue, fallback) = if error == Status::PermissionDenied {
                        (MessageIssue::MissingKey, UNAVAILABLE)
                    } else {
                        (MessageIssue::Invalid, INVALID)
                    };
                    self.issues
                        .0
                        .insert((id, m.key.ok_or(Status::Protocol)?.message_id), issue);
                    // Plain desktop consumers still need a readable fallback.
                    text(fallback)
                }
            };
            m.body = Some(body);
        } else if matches!(
            m.body.as_ref().and_then(|b| b.content.as_ref()),
            Some(Content::Sealed(_))
        ) {
            return Err(Status::Protocol);
        }
        Ok(())
    }

    fn draft(&self, viewer: i32, state: &rl::DialogState) -> Option<String> {
        if state.draft.len() > MAX_WIRE_DRAFT {
            return None;
        }
        let encoded = STANDARD
            .decode(state.draft.strip_prefix(DRAFT_PREFIX)?)
            .ok()?;
        let envelope = rl::SealedMessage::decode(&encoded).ok()?;
        if !envelope.file_id.is_empty() {
            return None;
        }
        let context = Context {
            room: state.conversation_id,
            author: viewer,
            operation: None,
        };
        let bytes = context.open(&self.secret, &self.public, &envelope).ok()?;
        let value = std::str::from_utf8(&bytes).ok()?;
        (value.len() <= MAX_DRAFT_BYTES && !value.contains('\0')).then(|| value.to_owned())
    }
}

fn text(value: &str) -> rl::MessageBody {
    rl::MessageBody {
        content: Some(Content::Text(rl::TextContent {
            text: value.to_owned(),
            ..Default::default()
        })),
    }
}

fn attachment(body: &rl::MessageBody) -> Result<&[u8]> {
    let content = body.content.as_ref().ok_or(Status::Invalid)?;
    match content {
        Content::Text(t) if t.mentions.is_empty() && message_text::valid(&t.text, 4096) => Ok(&[]),
        Content::Image(i) if i.thumbnail.is_none() && valid_content(content) => {
            Ok(&i.image.as_ref().ok_or(Status::Invalid)?.file_id)
        }
        Content::Audio(a) if valid_content(content) => {
            Ok(&a.file.as_ref().ok_or(Status::Invalid)?.file_id)
        }
        Content::File(f) if valid_content(content) => Ok(&f.file_id),
        _ => Err(Status::Invalid),
    }
}

impl Client {
    pub fn message_issues(&self) -> &MessageIssues {
        self.inner.message_issues()
    }

    pub fn device_secret(&self) -> &[u8] {
        self.inner.device_secret()
    }
    pub fn set_device_secret(&mut self, secret: &[u8]) -> Result<()> {
        self.inner.set_device_secret(secret)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    /// Project with the last RPC reply before making another request.
    pub fn message_issues(&self) -> &MessageIssues {
        &self.private.issues
    }

    /// Only the platform's protected credential store should persist this value.
    pub fn device_secret(&self) -> &[u8] {
        &self.private.secret
    }
    pub fn set_device_secret(&mut self, secret: &[u8]) -> Result<()> {
        self.private.install(secret)
    }
    pub(crate) fn remember_file(&mut self, file_id: &[u8], material: Zeroizing<Vec<u8>>) {
        self.private.remember(file_id, material);
    }
    pub(crate) fn file_key(&self, file_id: &[u8]) -> Option<&[u8]> {
        self.private.file(file_id)
    }
    pub(crate) fn pending_file_id(&self, room: i64, op: &[u8]) -> Option<&[u8]> {
        self.private
            .pending
            .iter()
            .find(|p| p.room == room && p.operation == op)
            .map(|p| p.envelope.file_id.as_slice())
    }
    pub(super) async fn publish_key(&mut self) -> Result<()> {
        if self.private.secret.is_empty() {
            self.private.install(&envelope::generate())?;
        }
        let key = rl::PublishDeviceKeyRequest {
            public_key: self.private.public.clone(),
        };
        match self.transport_request(Input::PublishDeviceKey(key)).await? {
            Output::PublishDeviceKey(_) => Ok(()),
            Output::Error(e) => Err(classify(&e)),
            _ => Err(Status::Protocol),
        }
    }

    pub(crate) async fn check_recipient(&mut self, peer_id: i32) -> Result<()> {
        match self.roster(peer_id).await {
            Ok(_) => Ok(()),
            Err(ProtectError::Local(status)) => Err(status),
            Err(ProtectError::Remote(error)) => Err(classify(&error)),
        }
    }

    async fn roster(&mut self, peer_id: i32) -> Protected<Vec<rl::DeviceKey>> {
        ensure(self.id > 1 && peer_id > 1 && !self.private.public.is_empty())?;
        let query = Input::GetDeviceKeys(rl::GetDeviceKeysRequest { peer_id });
        let devices = match self.transport_request(query).await? {
            Output::GetDeviceKeys(r) => r.devices,
            Output::Error(e) => return Err(ProtectError::Remote(e)),
            _ => return Err(Status::Protocol.into()),
        };
        let mine = devices.iter().filter(|d| d.user_id == self.id).count();
        let theirs = devices.iter().filter(|d| d.user_id == peer_id).count();
        if mine > ripple_wire::MAX_ACTIVE_SESSIONS
            || theirs > ripple_wire::MAX_ACTIVE_SESSIONS
            || !devices
                .iter()
                .any(|d| d.user_id == self.id && d.public_key == self.private.public)
            || devices
                .iter()
                .any(|d| d.user_id != self.id && d.user_id != peer_id)
        {
            return Err(Status::Protocol.into());
        }
        if theirs == 0 {
            return Err(ProtectError::Remote(rl::Error {
                code: rl::ErrorCode::PeerOffline as i32,
                ..Default::default()
            }));
        }
        Ok(devices)
    }

    async fn message(&mut self, input: &rl::SendMessageRequest) -> Protected<rl::SealedMessage> {
        let id = input.conversation_id;
        let other = if id as i32 == self.id {
            (id >> 32) as i32
        } else {
            id as i32
        };
        ensure(id == conversation(self.id, other) && crate::valid_uuid(&input.client_message_id))?;
        let body = input.body.as_ref().ok_or(Status::Invalid)?;
        let file = attachment(body)?;
        let encoded = Zeroizing::new(body.encode_to_vec().map_err(|_| Status::Invalid)?);
        let hash: [u8; 32] = Sha256::digest(&encoded).into();
        let op = &input.client_message_id;
        if let Some(retry) = self
            .private
            .pending
            .iter()
            .find(|v| v.room == id && &v.operation == op)
        {
            ensure(retry.hash == hash)?;
            return Ok(retry.envelope.clone());
        }
        let mut content = Zeroizing::new(Vec::new());
        if !file.is_empty() {
            let material = self.file_key(file).ok_or(Status::Invalid)?;
            ensure(material.len() == FILE_MATERIAL)?;
            content.extend(material);
        }
        content.extend_from_slice(&encoded);
        let devices = self.roster(other).await?;
        let context = Context {
            room: id,
            author: self.id,
            operation: Some(op),
        };
        let sealed = context.seal(&self.private.secret, devices, file.to_vec(), &content)?;
        self.private.pending.push_front(Pending {
            room: id,
            operation: op.clone(),
            hash,
            envelope: sealed.clone(),
        });
        self.private.pending.truncate(32);
        Ok(sealed)
    }

    pub(super) async fn protected_request(&mut self, input: Input) -> Result<Output> {
        let needs_keys = match &input {
            Input::SendMessage(send) => is_private_chat(send.conversation_id),
            Input::SyncDialogs(sync) => sync.patch.as_ref().is_some_and(|p| {
                is_private_chat(p.conversation_id)
                    && p.draft.as_ref().is_some_and(|s| !s.is_empty())
            }),
            _ => false,
        };
        if !needs_keys {
            return self.transport_request(input).await;
        }
        if let Input::SendMessage(send) = &input {
            if let Some(store) = &self.delivery {
                if let Some(saved) = store.retry(send)? {
                    return self.submit_saved(saved).await;
                }
            }
        }
        // A Conflict explicitly rejects a stale device roster before writing. Rewrap
        // once. A lost reply is ambiguous and must keep its original ciphertext.
        for attempt in 0..=1 {
            let mut wire = input.clone();
            match self.protect(&mut wire).await {
                Err(ProtectError::Local(status)) => return Err(status),
                Err(ProtectError::Remote(error)) => {
                    self.error = rl::ErrorCode::try_from(error.code).ok();
                    return Ok(Output::Error(error));
                }
                Ok(()) => {}
            }
            if let (Some(store), Input::SendMessage(original), Input::SendMessage(sealed)) =
                (&mut self.delivery, &input, &mut wire)
            {
                sealed.allow_pending = true;
                let saved = store.enqueue(original, sealed)?;
                return self.submit_saved(saved).await;
            }
            let output = self.transport_request(wire).await?;
            if !matches!(&output, Output::Error(e) if e.code() == rl::ErrorCode::Conflict) {
                return Ok(output);
            }
            if let Input::SendMessage(send) = &input {
                self.private.pending.retain(|v| {
                    v.room != send.conversation_id || v.operation != send.client_message_id
                });
            }
            if attempt == 1 {
                return Ok(output);
            }
        }
        unreachable!()
    }

    async fn protect(&mut self, input: &mut Input) -> Protected<()> {
        match input {
            Input::SendMessage(send) if is_private_chat(send.conversation_id) => {
                let sealed = self.message(send).await?;
                send.body = Some(rl::MessageBody {
                    content: Some(Content::Sealed(sealed)),
                });
            }
            Input::SyncDialogs(sync) => {
                if let Some(patch) = sync
                    .patch
                    .as_mut()
                    .filter(|p| is_private_chat(p.conversation_id))
                {
                    if let Some(draft) = patch.draft.as_mut().filter(|s| !s.is_empty()) {
                        ensure(draft.len() <= MAX_DRAFT_BYTES && !draft.contains('\0'))?;
                        let devices = self.roster(self.id).await?;
                        let context = Context {
                            room: patch.conversation_id,
                            author: self.id,
                            operation: None,
                        };
                        let sealed = context.seal(
                            &self.private.secret,
                            devices,
                            Vec::new(),
                            draft.as_bytes(),
                        )?;
                        *draft = format!(
                            "{DRAFT_PREFIX}{}",
                            STANDARD.encode(sealed.encode_to_vec().map_err(|_| Status::Invalid)?)
                        );
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn unprotect(&mut self, output: &mut Output) -> Result<()> {
        self.private.issues.0.clear();
        match output {
            Output::GetUpdates(page) => {
                for event in &mut page.events {
                    if let Some(rl::sync_event::Update::Message(m)) = &mut event.update {
                        self.private.receive(m)?;
                    }
                }
            }
            Output::GetHistory(page) => {
                for message in &mut page.messages {
                    self.private.receive(message)?;
                }
            }
            Output::ListConversations(list) => {
                for row in &mut list.conversations {
                    if let Some(message) = &mut row.last_message {
                        self.private.receive(message)?;
                    }
                }
            }
            Output::SetMute(reply) => {
                if let Some(message) = reply
                    .conversation
                    .as_mut()
                    .and_then(|r| r.last_message.as_mut())
                {
                    self.private.receive(message)?;
                }
            }
            Output::SyncDialogs(page) => {
                for state in &mut page.dialogs {
                    if is_private_chat(state.conversation_id) && !state.draft.is_empty() {
                        state.draft = self.private.draft(self.id, state).unwrap_or_default();
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
