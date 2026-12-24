use crate::service::conversation_service::PrivateChat;
use ripple_wire::pb::{self, ErrorCode};

// Live delivery and gap recovery must use the same visibility boundary.
pub(crate) fn event(
    message: pb::ChatMessage,
    chat: &PrivateChat,
    viewer: i32,
    index: usize,
) -> Result<pb::SyncEvent, ErrorCode> {
    let key = message.key.ok_or(ErrorCode::Internal)?;
    if !chat.can_read(viewer, key.conversation_id) {
        return Err(ErrorCode::PermissionDenied);
    }
    Ok(pb::SyncEvent {
        sync_seq: (index + 1) as i64,
        update: Some(pb::sync_event::Update::Message(Box::new(message))),
    })
}
