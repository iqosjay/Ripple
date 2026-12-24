use super::conversation_service::PrivateChat;
use crate::{push, repository::message_repository::MessageRepository};
use ripple_wire::pb::{self, response::Payload as Response, ErrorCode};

pub(super) fn updates(
    messages: &MessageRepository,
    chat: &PrivateChat,
    viewer: i32,
    input: pb::GetUpdatesRequest,
) -> Result<Response, ErrorCode> {
    if !(0..=messages.len() as i64).contains(&input.after_seq) || input.limit > 256 {
        return Err(ErrorCode::InvalidArgument);
    }
    let start = input.after_seq as usize;
    let limit = if input.limit == 0 {
        50
    } else {
        input.limit.min(128) as usize
    };
    let end = messages.len().min(start + limit);
    let events = (start..end)
        .map(|index| push::event(messages, chat, viewer, index))
        .collect::<Result<_, _>>()?;
    Ok(Response::GetUpdates(pb::GetUpdatesResponse {
        events,
        through_seq: messages.len() as i64,
        has_more: end < messages.len(),
    }))
}
