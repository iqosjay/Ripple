use super::mysql_messages::MysqlMessages;
use crate::common::clock::unix_millis;
use crate::service::conversation_service::PrivateChat;
use ripple_wire::pb::{self, ErrorCode};
use std::{collections::HashMap, io, sync::RwLock};

const MAX_MESSAGES: usize = 4096;

pub(crate) struct MessageRepository(Storage);

enum Storage {
    Memory(RwLock<MemoryMessages>),
    Mysql(MysqlMessages),
}

impl Default for MessageRepository {
    fn default() -> Self {
        Self(Storage::Memory(RwLock::default()))
    }
}

impl MessageRepository {
    pub(crate) fn mysql(pool: mysql::Pool, chat: &PrivateChat) -> io::Result<Self> {
        Ok(Self(Storage::Mysql(MysqlMessages::new(pool, chat)?)))
    }

    pub(crate) fn persistent(&self) -> bool {
        matches!(self.0, Storage::Mysql(_))
    }

    pub(crate) fn latest(&self) -> Result<usize, ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => {
                Ok(store.read().map_err(|_| ErrorCode::Internal)?.entries.len())
            }
            Storage::Mysql(store) => store.latest(),
        }
    }

    pub(crate) fn range(
        &self,
        viewer: i32,
        after: usize,
        limit: usize,
    ) -> Result<(usize, Vec<pb::ChatMessage>), ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => {
                let store = store.read().map_err(|_| ErrorCode::Internal)?;
                let page = store
                    .entries
                    .get(after..)
                    .ok_or(ErrorCode::InvalidArgument)?;
                Ok((store.entries.len(), page[..page.len().min(limit)].to_vec()))
            }
            Storage::Mysql(store) => store.range(viewer, after, limit),
        }
    }

    pub(crate) fn get(&self, viewer: i32, index: usize) -> Result<pb::ChatMessage, ErrorCode> {
        self.range(viewer, index, 1)
            .map_err(|code| {
                if code == ErrorCode::InvalidArgument {
                    ErrorCode::NotFound
                } else {
                    code
                }
            })?
            .1
            .pop()
            .ok_or(ErrorCode::NotFound)
    }

    pub(crate) fn append(
        &self,
        sender: i32,
        input: pb::SendMessageRequest,
    ) -> Result<pb::SendMessageResponse, ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => store
                .write()
                .map_err(|_| ErrorCode::Internal)?
                .append(sender, input),
            Storage::Mysql(store) => store.append(sender, input),
        }
    }
}

#[derive(Default)]
struct MemoryMessages {
    entries: Vec<pb::ChatMessage>,
    by_sender: HashMap<(i32, Vec<u8>), usize>,
}

impl MemoryMessages {
    fn append(
        &mut self,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<pb::SendMessageResponse, ErrorCode> {
        let operation = (sender_id, input.client_message_id.clone());
        if let Some(&index) = self.by_sender.get(&operation) {
            let existing = &self.entries[index];
            if input.body != existing.body {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok(pb::SendMessageResponse {
                key: existing.key,
                created_at: existing.created_at,
            });
        }
        let index = self.entries.len();
        if index >= MAX_MESSAGES {
            return Err(ErrorCode::Unavailable);
        }
        let key = Some(pb::MessageKey {
            conversation_id: input.conversation_id,
            message_id: index as i64 + 1,
        });
        let created_at = unix_millis();
        self.entries.push(pb::ChatMessage {
            key,
            sender_id,
            created_at,
            client_message_id: input.client_message_id,
            body: input.body,
            ..Default::default()
        });
        self.by_sender.insert(operation, index);
        Ok(pb::SendMessageResponse { key, created_at })
    }
}
