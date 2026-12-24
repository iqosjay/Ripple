use super::Backend;
use crate::{common::valid_id, push, session::SessionManager};
use ripple_wire::{
    message_text,
    pb::{self, response::Payload as Response, ErrorCode},
};

impl Backend {
    pub(super) fn send(
        &self,
        sessions: &SessionManager,
        sender_id: i32,
        input: pb::SendMessageRequest,
    ) -> Result<Response, ErrorCode> {
        if !self.chat.can_read(sender_id, input.conversation_id)
            || !valid_id(&input.client_message_id)
        {
            return Err(ErrorCode::InvalidArgument);
        }
        let content = input
            .body
            .as_ref()
            .and_then(|body| body.content.as_ref())
            .ok_or(ErrorCode::InvalidArgument)?;
        if let pb::message_body::Content::Text(text) = content {
            if !message_text::valid(&text.text, self.max_text_bytes) || !text.mentions.is_empty() {
                return Err(ErrorCode::InvalidArgument);
            }
        } else {
            self.files.validate_media(sender_id, content)?;
        }

        // A published file is immutable. No file lock is held while appending the message.
        let mut messages = self.messages.write().map_err(|_| ErrorCode::Internal)?;
        let (reply, inserted) = messages.append(sender_id, input)?;
        if inserted {
            push::publish(sessions, &self.chat, messages.len());
        }
        Ok(Response::SendMessage(reply))
    }
}
