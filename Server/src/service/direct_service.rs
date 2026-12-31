//! A packed ID identifies a pair, never its permission to exchange messages.
use super::{
    conversation_service::PrivateChat, email_auth::EmailAuth, receipt_service::validate_ids,
};
use crate::repository::database::{connection, unavailable};
use crate::{
    common::valid_id,
    repository::{message_state::Action, mysql_messages::MysqlMessages},
    session::Identity,
};
use mysql::prelude::Queryable;
use ripple_wire::{
    message_text,
    message_text::MAX_TEXT_BYTES,
    rl::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
};
use rl::{download_chunk_request::Source, message_body::Content};

type Result<T> = std::result::Result<T, ErrorCode>;

pub(super) fn handles(request: &Request) -> bool {
    match request {
        Request::SendMessage(r) => r.conversation_id > i64::from(i32::MAX),
        Request::GetSendStatus(_) => true,
        Request::ReportRead(r) => r.conversation_id > i64::from(i32::MAX),
        Request::GetHistory(r) => r.conversation_id > i64::from(i32::MAX),
        Request::BeginUpload(_)
        | Request::UploadChunk(_)
        | Request::GetUpload(_)
        | Request::FinishUpload(_)
        | Request::CancelUpload(_)
        | Request::DownloadChunk(_)
        | Request::ListConversations(_)
        | Request::ReportDelivered(_)
        | Request::ClearPrivateHistory(_)
        | Request::DeleteMessages(_) => true,
        _ => false,
    }
}

fn pair(uid: i32, id: i64) -> Result<PrivateChat> {
    let chat =
        PrivateChat::new([id as i32, (id >> 32) as i32]).map_err(|_| ErrorCode::InvalidArgument)?;
    if !chat.can_read(uid, id) {
        return Err(ErrorCode::PermissionDenied);
    }
    Ok(chat)
}

pub(super) fn request(
    service: &EmailAuth,
    identity: &Identity,
    request: Request,
    actions: Option<&super::chat_actions::Watch>,
) -> Result<Response> {
    let pool = &service.sessions().pool;
    let events = &service.inbox_events;
    let bot = &service.bot;
    let uid = identity.key.user_id;
    let storage = || service.files.as_ref().ok_or(ErrorCode::UnsupportedMethod);
    let id = match &request {
        Request::BeginUpload(r) => {
            if r.purpose == rl::FilePurpose::UserAvatar as i32 {
                return storage()?.upload(uid, request);
            }
            if r.purpose != rl::FilePurpose::Chat as i32 {
                return Err(ErrorCode::InvalidArgument);
            }
            let has_friend: Option<u8> = connection(pool)?.exec_first(
                "SELECT 1 FROM ripple_contacts WHERE (low_user=? OR high_user=?) AND active_pair=1 AND state=2 LIMIT 1",
                (uid, uid)
            ).map_err(unavailable)?;
            if has_friend.is_none() {
                return Err(ErrorCode::PermissionDenied);
            }
            return storage()?.upload(uid, request);
        }
        Request::UploadChunk(_)
        | Request::GetUpload(_)
        | Request::FinishUpload(_)
        | Request::CancelUpload(_) => {
            return storage()?.upload(uid, request);
        }
        Request::DownloadChunk(r) => {
            if let Some(Source::UserId(owner)) = r.source {
                let profile =
                    crate::repository::profile_repository::get(&mut connection(pool)?, owner)?;
                if r.file_id.is_empty() || profile.avatar_file_id != r.file_id {
                    return Err(ErrorCode::PermissionDenied);
                }
                return storage()?
                    .download_avatar(r.clone())
                    .map(Response::DownloadChunk);
            }
            let Some(Source::Message(key)) = r.source else {
                return Err(ErrorCode::PermissionDenied);
            };
            let chat = pair(uid, key.conversation_id)?;
            let messages = MysqlMessages::friends(pool.clone(), chat);
            return storage()?.download(&messages, &chat, uid, r.clone());
        }
        Request::ListConversations(r) => return MysqlMessages::inbox(pool, uid, r),
        Request::SendMessage(r) => r.conversation_id,
        Request::GetSendStatus(r) => r.conversation_id,
        Request::GetHistory(r) => r.conversation_id,
        Request::ReportRead(r) => r.conversation_id,
        Request::ReportDelivered(r) => r.conversation_id,
        Request::ClearPrivateHistory(r) => r.conversation_id,
        Request::DeleteMessages(r) => r.conversation_id,
        _ => return Err(ErrorCode::UnsupportedMethod),
    };
    let chat = pair(uid, id)?;
    let store = MysqlMessages::friends(pool.clone(), chat);
    let response = match request {
        Request::GetHistory(r) => return store.history(uid, r),
        Request::GetSendStatus(r) => {
            if !valid_id(&r.client_message_id) {
                return Err(ErrorCode::InvalidArgument);
            }
            return Ok(Response::GetSendStatus(rl::GetSendStatusResponse {
                result: store.send_status(uid, &r.client_message_id)?,
            }));
        }
        Request::SendMessage(r) => {
            if !valid_id(&r.client_message_id) {
                return Err(ErrorCode::InvalidArgument);
            }
            let body = r.body.as_ref().ok_or(ErrorCode::InvalidArgument)?;
            let content = body.content.as_ref().ok_or(ErrorCode::InvalidArgument)?;
            let answer = if chat.members.contains(&super::bot::ID) {
                match content {
                    Content::Text(text) => {
                        if !text.mentions.is_empty()
                            || !message_text::valid(&text.text, MAX_TEXT_BYTES)
                        {
                            return Err(ErrorCode::InvalidArgument);
                        }
                    }
                    _ => storage()?.validate_media(uid, content)?,
                }
                Some(bot.reply(body))
            } else {
                let Content::Sealed(message) = content else {
                    return Err(ErrorCode::InvalidArgument);
                };
                if r.allow_pending {
                    let receipt = store.admit(identity, &r, |tx, id| {
                        storage()?.reserve_sealed(tx, uid, id)
                    })?;
                    if receipt.state == rl::SendState::Accepted as i32 {
                        service.delivery.wake();
                        if let Some(watch) = actions {
                            watch.clear(chat.members[1 - chat.index(uid)?]);
                        }
                    }
                    // Only the worker may publish an inbox event after the final commit.
                    return Ok(Response::SendMessage(receipt));
                }
                if !message.file_id.is_empty() {
                    storage()?.validate_sealed(uid, &message.file_id)?;
                }
                None
            };
            let wake = matches!(answer, Some(super::bot::Reply::Question));
            let cancel = matches!(
                answer,
                Some(super::bot::Reply::Reset | super::bot::Reply::Stop)
            );
            let (sent, inserted) = store.append(identity, r, answer)?;
            if inserted {
                if wake || cancel {
                    bot.changes.publish(&[uid]);
                    if wake {
                        bot.wake();
                    }
                } else if let Some(watch) = actions {
                    watch.clear(chat.members[1 - chat.index(uid)?]);
                }
            }
            Response::SendMessage(sent)
        }
        Request::ReportRead(r) => {
            validate_ids(&r.message_ids)?;
            let (receipts, _) = store.change(uid, &r.message_ids, Action::Read)?;
            Response::ReportRead(rl::ReportReadResponse { receipts })
        }
        Request::ReportDelivered(r) => {
            validate_ids(&r.message_ids)?;
            let (receipts, _) = store.change(uid, &r.message_ids, Action::Delivered)?;
            Response::ReportDelivered(rl::ReportDeliveredResponse { receipts })
        }
        Request::ClearPrivateHistory(r) => {
            if !valid_id(&r.operation_id) || r.through_message_id <= 0 {
                return Err(ErrorCode::InvalidArgument);
            }
            store.clear_private_history(uid, &r)?;
            if chat.members.contains(&super::bot::ID) {
                bot.changes.publish(&[uid]);
            }
            Response::ClearPrivateHistory(rl::ClearPrivateHistoryResponse {
                conversation_id: chat.id,
                through_message_id: r.through_message_id,
            })
        }
        Request::DeleteMessages(r) => {
            validate_ids(&r.message_ids)?;
            if !valid_id(&r.operation_id) {
                return Err(ErrorCode::InvalidArgument);
            }
            store.change(uid, &r.message_ids, Action::Delete(&r))?;
            if chat.members.contains(&super::bot::ID) {
                bot.changes.publish(&[uid]);
            }
            Response::DeleteMessages(rl::DeleteMessagesResponse {
                deleted_message_ids: r.message_ids,
            })
        }
        _ => return Err(ErrorCode::UnsupportedMethod),
    };
    events.publish(&chat.members);
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_id_requires_canonical_order_and_membership() {
        let chat = PrivateChat::new([10003, 10001]).unwrap();
        assert_eq!(pair(10003, chat.id).unwrap().members, [10001, 10003]);
        assert!(pair(10002, chat.id).is_err());
        assert!(pair(10001, (10001i64 << 32) | 10003).is_err());
        assert!(pair(10001, (10001i64 << 32) | 10001).is_err());
        assert!(pair(10001, -1).is_err());
    }
}
