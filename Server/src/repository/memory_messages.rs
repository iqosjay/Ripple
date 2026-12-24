use prost::Message;
use ripple_wire::pb::{self, ErrorCode};
use std::collections::HashMap;

use super::{
    message_repository::Positions,
    message_state::{fingerprint, Action, Changes, EventKind, EventRef, MessageState},
};
use crate::{common::clock::unix_millis, push, service::conversation_service::PrivateChat};

const MAX_MESSAGES: usize = 4096;
const MAX_DELETE_OPERATIONS: usize = MAX_MESSAGES * 4;

struct Entry {
    state: MessageState,
    message: pb::ChatMessage,
    erased_digest: Option<[u8; 32]>,
}

pub(super) struct MemoryMessages {
    chat: PrivateChat,
    entries: Vec<Entry>,
    by_sender: HashMap<(i32, Vec<u8>), usize>,
    events: [Vec<EventRef>; 2],
    deletions: HashMap<(i32, Vec<u8>), [u8; 32]>,
}

impl MemoryMessages {
    pub(super) fn new(chat: PrivateChat) -> Self {
        Self {
            chat,
            entries: Vec::new(),
            by_sender: HashMap::new(),
            events: Default::default(),
            deletions: HashMap::new(),
        }
    }

    pub(super) fn latest(&self) -> Positions {
        self.events.each_ref().map(Vec::len)
    }

    fn entry(&self, id: i64) -> Result<&Entry, ErrorCode> {
        let index = usize::try_from(id)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or(ErrorCode::NotFound)?;
        self.entries.get(index).ok_or(ErrorCode::NotFound)
    }

    pub(super) fn get(
        &self,
        viewer: i32,
        id: i64,
    ) -> Result<(MessageState, pb::MessageBody), ErrorCode> {
        let entry = self.entry(id)?;
        if !entry.state.visible(viewer) {
            return Err(ErrorCode::NotFound);
        }
        Ok((
            entry.state,
            entry.message.body.clone().ok_or(ErrorCode::Internal)?,
        ))
    }

    pub(super) fn range(
        &self,
        viewer: i32,
        after: usize,
        limit: usize,
    ) -> Result<(usize, Vec<pb::SyncEvent>), ErrorCode> {
        let events = &self.events[self.chat.index(viewer)?];
        let page = events.get(after..).ok_or(ErrorCode::InvalidArgument)?;
        let mut result = Vec::with_capacity(page.len().min(limit));
        for (offset, event) in page.iter().take(limit).enumerate() {
            let entry = self.entry(event.id)?;
            let seq = (after + offset + 1) as i64;
            result.push(push::event(seq, event.kind, viewer, entry.state, || {
                Ok(entry.message.clone())
            })?);
        }
        Ok((events.len(), result))
    }

    pub(super) fn append(
        &mut self,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<(pb::SendMessageResponse, Positions), ErrorCode> {
        let operation = (sender_id, input.client_message_id.clone());
        let body = input.body.ok_or(ErrorCode::InvalidArgument)?;
        if let Some(&index) = self.by_sender.get(&operation) {
            let existing = &self.entries[index];
            let same = match existing.erased_digest {
                Some(digest) => fingerprint(&body.encode_to_vec()) == digest,
                None => existing.message.body.as_ref() == Some(&body),
            };
            if !same {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok((
                pb::SendMessageResponse {
                    key: existing.message.key,
                    created_at: existing.message.created_at,
                },
                self.latest(),
            ));
        }
        let index = self.entries.len();
        if index >= MAX_MESSAGES {
            return Err(ErrorCode::Unavailable);
        }
        let id = index as i64 + 1;
        let state = MessageState::new(self.chat, id, sender_id)?;
        let key = Some(state.key);
        let created_at = unix_millis();
        let message = pb::ChatMessage {
            key,
            sender_id,
            created_at,
            client_message_id: input.client_message_id,
            body: Some(body),
            ..Default::default()
        };
        self.entries.push(Entry {
            state,
            message,
            erased_digest: None,
        });
        self.by_sender.insert(operation, index);
        for (events, viewer) in self.events.iter_mut().zip(self.chat.members) {
            events.push(EventRef {
                viewer,
                id,
                kind: EventKind::Message,
            });
        }
        Ok((pb::SendMessageResponse { key, created_at }, self.latest()))
    }

    pub(super) fn change(
        &mut self,
        actor: i32,
        ids: &[i64],
        action: Action<'_>,
    ) -> Result<(Vec<pb::Receipt>, Positions), ErrorCode> {
        let operation = action
            .operation()
            .map(|(id, hash)| ((actor, id.to_vec()), hash));
        if let Some((key, hash)) = &operation {
            if let Some(previous) = self.deletions.get(key) {
                if previous != hash {
                    return Err(ErrorCode::IdempotencyMismatch);
                }
                return Ok((Vec::new(), self.latest()));
            }
            if self.deletions.len() >= MAX_DELETE_OPERATIONS {
                return Err(ErrorCode::Unavailable);
            }
        }
        let states = ids
            .iter()
            .map(|&id| Ok(self.entry(id)?.state))
            .collect::<Result<Vec<_>, ErrorCode>>()?;
        let changes = Changes::plan(actor, action, states)?;
        // All IDs and permissions have been checked. No partial batch can become visible.
        if let Some((key, hash)) = operation {
            self.deletions.insert(key, hash);
        }
        for (&id, receipt) in ids.iter().zip(&changes.receipts) {
            let state = &mut self.entries[id as usize - 1].state;
            state.delivered_at = receipt.delivered_at;
            state.read_at = receipt.read_at;
        }
        for event in changes.events {
            if event.kind == EventKind::Deleted {
                let state = &mut self.entries[event.id as usize - 1].state;
                if event.viewer == state.author {
                    state.author_deleted = true;
                } else {
                    state.reader_deleted = true;
                }
            }
            let index = usize::from(event.viewer == self.chat.members[1]);
            self.events[index].push(event);
        }
        for id in changes.erase {
            let entry = &mut self.entries[id as usize - 1];
            if let Some(body) = entry.message.body.take() {
                entry.erased_digest = Some(fingerprint(&body.encode_to_vec()));
            }
        }
        Ok((changes.receipts, self.latest()))
    }
}
