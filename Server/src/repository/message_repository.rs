use crate::common::clock::unix_millis;
use ripple_wire::pb::{self, ErrorCode};
use std::collections::HashMap;

const MAX_MESSAGES: usize = 4096;

// All indices belong to one conversation. Hold the write lock across append and publication.
#[derive(Default)]
pub(crate) struct MessageRepository {
    entries: Vec<pb::ChatMessage>,
    by_sender: HashMap<(i32, Vec<u8>), usize>,
}

impl MessageRepository {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&pb::ChatMessage> {
        self.entries.get(index)
    }

    pub(crate) fn append(
        &mut self,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<(pb::SendMessageResponse, bool), ErrorCode> {
        let operation = (sender_id, input.client_message_id.clone());
        if let Some(&index) = self.by_sender.get(&operation) {
            let existing = &self.entries[index];
            if input.body != existing.body {
                return Err(ErrorCode::IdempotencyMismatch);
            }
            return Ok((
                pb::SendMessageResponse {
                    key: existing.key,
                    created_at: existing.created_at,
                },
                false,
            ));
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
        Ok((pb::SendMessageResponse { key, created_at }, true))
    }
}
