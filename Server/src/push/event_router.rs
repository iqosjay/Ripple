use crate::repository::message_state::{EventKind, MessageState};
use ripple_wire::pb::{self, sync_event::Update, ErrorCode};

// Replay and push project the current state. A stale event must never resurrect a deleted body.
pub(crate) fn event(
    seq: i64,
    kind: EventKind,
    viewer: i32,
    state: MessageState,
    message: impl FnOnce() -> Result<pb::ChatMessage, ErrorCode>,
) -> Result<pb::SyncEvent, ErrorCode> {
    if viewer != state.author && viewer != state.reader {
        return Err(ErrorCode::PermissionDenied);
    }
    let author_summary = (viewer == state.author).then(|| state.summary());
    let update = match (kind, state.visible(viewer)) {
        (EventKind::Message, true) => {
            let mut message = message()?;
            if message.key != Some(state.key)
                || message.sender_id != state.author
                || message.body.is_none()
            {
                return Err(ErrorCode::Internal);
            }
            message.author_summary = author_summary;
            message.my_receipt = (viewer == state.reader).then(|| state.receipt());
            Update::Message(Box::new(message))
        }
        (EventKind::Receipt, true) => Update::Receipt(pb::ReceiptChanged {
            receipt: Some(state.receipt()),
            author_summary,
        }),
        (EventKind::Receipt, false) => Update::Suppressed(pb::Suppressed {}),
        (EventKind::Deleted, true) => return Err(ErrorCode::Internal),
        (_, false) => Update::Deleted(pb::MessagesDeleted {
            conversation_id: state.key.conversation_id,
            message_ids: vec![state.key.message_id],
        }),
    };
    Ok(pb::SyncEvent {
        sync_seq: seq,
        update: Some(update),
    })
}
