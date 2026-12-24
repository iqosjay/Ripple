use super::conversation_service::PrivateChat;
use crate::{push, repository::message_repository::MessageRepository};
use ripple_wire::pb::{self, response::Payload as Response, ErrorCode};

pub(super) fn updates(
    messages: &MessageRepository,
    chat: &PrivateChat,
    viewer: i32,
    input: pb::GetUpdatesRequest,
) -> Result<Response, ErrorCode> {
    if input.limit > 256 {
        return Err(ErrorCode::InvalidArgument);
    }
    let start = usize::try_from(input.after_seq).map_err(|_| ErrorCode::InvalidArgument)?;
    let limit = if input.limit == 0 {
        50
    } else {
        input.limit.min(128) as usize
    };
    let (latest, page) = messages.range(viewer, start, limit)?;
    let end = start + page.len();
    let events = page
        .into_iter()
        .enumerate()
        .map(|(offset, message)| push::event(message, chat, viewer, start + offset))
        .collect::<Result<_, _>>()?;
    Ok(Response::GetUpdates(pb::GetUpdatesResponse {
        events,
        through_seq: latest as i64,
        has_more: end < latest,
    }))
}
