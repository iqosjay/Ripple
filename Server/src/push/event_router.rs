use crate::{
    repository::message_repository::MessageRepository, service::conversation_service::PrivateChat,
};
use ripple_wire::pb::{self, ErrorCode};

// Live delivery and gap recovery must use the same visibility boundary.
pub(crate) fn event(
    messages: &MessageRepository,
    chat: &PrivateChat,
    viewer: i32,
    index: usize,
) -> Result<pb::SyncEvent, ErrorCode> {
    let message = messages.get(index).ok_or(ErrorCode::NotFound)?;
    let key = message.key.ok_or(ErrorCode::Internal)?;
    if !chat.can_read(viewer, key.conversation_id) {
        return Err(ErrorCode::PermissionDenied);
    }
    Ok(pb::SyncEvent {
        sync_seq: (index + 1) as i64,
        update: Some(pb::sync_event::Update::Message(Box::new(message.clone()))),
    })
}
