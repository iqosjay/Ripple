//! Each write and its retry record share the transaction that checked membership.
use super::change_events::{ChangeEvents, ChangeWatch};
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::group_repository::{Groups, Member, Room, Store},
};
use aws_lc_rs::digest::{digest, SHA256};
use ripple_wire::{
    message_text,
    message_text::MAX_TEXT_BYTES,
    rl::{self, request::Payload as Request, response::Payload as Response, ErrorCode},
};
use rl_runtime::Wire;

type Result<T> = std::result::Result<T, ErrorCode>;
const MAX_GROUPS: usize = 64;
const MAX_MEMBERS: usize = 128;

pub(super) fn handles(request: &Request) -> bool {
    match request {
        Request::SendMessage(input) => (1..=i64::from(i32::MAX)).contains(&input.conversation_id),
        Request::UpdateGroup(_)
        | Request::DecideJoin(_)
        | Request::ListJoinApplications(_)
        | Request::ReportRead(_)
        | Request::CreateGroup(_)
        | Request::JoinGroup(_)
        | Request::GetGroup(_)
        | Request::ListGroups(_)
        | Request::ListMembers(_)
        | Request::GetHistory(_)
        | Request::LeaveGroup(_)
        | Request::DissolveGroup(_)
        | Request::SetMute(_) => true,
        _ => false,
    }
}

fn operation(request: &Request) -> Option<&[u8]> {
    Some(match request {
        Request::UpdateGroup(r) => &r.operation_id,
        Request::DecideJoin(r) => &r.operation_id,
        Request::CreateGroup(r) => &r.operation_id,
        Request::JoinGroup(r) => &r.operation_id,
        Request::LeaveGroup(r) => &r.operation_id,
        Request::DissolveGroup(r) => &r.operation_id,
        Request::SetMute(r) => &r.operation_id,
        Request::SendMessage(r) => &r.client_message_id,
        _ => return None,
    })
}

impl Groups {
    pub(super) fn file_message(&self, uid: i32, key: rl::MessageKey) -> Result<rl::ChatMessage> {
        let id = group_id(key.conversation_id)?;
        self.transaction(false, |store| {
            check(store, id, uid, false)?;
            if key.message_id <= 0 {
                return Err(ErrorCode::PermissionDenied);
            }
            // Reuse history's membership intervals, including gaps after leaving and rejoining.
            store
                .history(id, uid, key.message_id - 1, true, 1)?
                .into_iter()
                .find(|message| message.key == Some(key))
                .ok_or(ErrorCode::PermissionDenied)
        })
    }

    pub(super) fn request(
        &self,
        user: &rl::User,
        mut request: Request,
        events: &ChangeEvents,
        watch: &mut Option<ChangeWatch>,
        files: Option<&super::file_service::FileService>,
    ) -> Result<Response> {
        let uid = user.user_id;
        if let Request::ListGroups(input) = &request {
            // Install the watch before reading the snapshot to avoid a lost wakeup.
            if !input.watch_changes {
                *watch = None;
            } else if watch.is_none() {
                *watch = Some(events.subscribe(uid));
            }
        }
        // Resolve file ownership outside the group transaction to avoid a nested pool checkout.
        if let Request::SendMessage(input) = &mut request {
            // Delivery preference is not part of the idempotent message.
            input.allow_pending = false;
            use rl::message_body::Content;
            match input.body.as_ref().and_then(|body| body.content.as_ref()) {
                Some(Content::Text(t))
                    if message_text::valid(&t.text, MAX_TEXT_BYTES) && t.mentions.is_empty() => {}
                Some(content @ (Content::Audio(_) | Content::File(_) | Content::Image(_))) => {
                    files
                        .ok_or(ErrorCode::UnsupportedMethod)?
                        .validate_media(uid, content)?;
                }
                _ => return Err(ErrorCode::InvalidArgument),
            }
        }
        let mut recipients = Vec::new();
        let write_tx = operation(&request).is_some() || matches!(request, Request::ReportRead(_));
        let reply = self.transaction(write_tx, |store| {
            if let Request::ReportRead(input) = request {
                let id = group_id(input.conversation_id)?;
                let room = check(store, id, uid, true)?;
                let (receipts, changed) =
                    store.mark_read(id, uid, &input.message_ids, unix_millis())?;
                if changed {
                    store.save(room)?;
                    recipients = store.members(id)?.into_iter().map(|m| m.user).collect();
                }
                return Ok(Response::ReportRead(rl::ReportReadResponse { receipts }));
            }
            let Some(key) = operation(&request) else {
                return read(store, uid, request);
            };
            if !valid_id(key) {
                return Err(ErrorCode::InvalidArgument);
            }
            let key = key.to_vec();
            let hash = digest(
                &SHA256,
                &request.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
            );
            if let Some((saved, bytes)) = store.replay(uid, &key)? {
                if saved != hash.as_ref() {
                    return Err(ErrorCode::IdempotencyMismatch);
                }
                return rl::Response::decode(&bytes).map_err(|_| ErrorCode::Internal);
            }
            // For departures capture the old roster before closing the intervals.
            let affected = match &request {
                Request::LeaveGroup(r) => Some(r.group_id),
                Request::DissolveGroup(r) => Some(r.group_id),
                _ => None,
            };
            if let Some(id) = affected {
                check(store, id, uid, true)?;
                recipients = store.members(id)?.into_iter().map(|m| m.user).collect();
            }
            let response = write(store, user, request)?;
            match &response {
                Response::SendMessage(r) => {
                    let id = group_id(r.key.ok_or(ErrorCode::Internal)?.conversation_id)?;
                    recipients = store.members(id)?.into_iter().map(|m| m.user).collect();
                }
                Response::UpdateGroup(r) => {
                    let id = r.group.as_ref().ok_or(ErrorCode::Internal)?.group_id;
                    recipients = store.members(id)?.into_iter().map(|m| m.user).collect();
                }
                Response::DecideJoin(r) => {
                    let app = r.application.as_ref().ok_or(ErrorCode::Internal)?;
                    recipients = store
                        .members(app.group_id)?
                        .into_iter()
                        .map(|m| m.user)
                        .collect();
                    if app.state() == rl::JoinState::Rejected {
                        recipients.push(app.applicant.as_ref().ok_or(ErrorCode::Internal)?.user_id);
                    }
                }
                Response::JoinGroup(r) => {
                    let id = r.application.as_ref().ok_or(ErrorCode::Internal)?.group_id;
                    recipients = store.members(id)?.into_iter().map(|m| m.user).collect();
                }
                Response::CreateGroup(_) | Response::SetMute(_) => recipients.push(uid),
                _ => {}
            }
            let visibility_changed = match &response {
                Response::LeaveGroup(_) | Response::DissolveGroup(_) => true,
                Response::JoinGroup(r) => r
                    .application
                    .as_ref()
                    .is_some_and(|a| a.state() == rl::JoinState::Accepted),
                Response::DecideJoin(r) => r
                    .application
                    .as_ref()
                    .is_some_and(|a| a.state() == rl::JoinState::Accepted),
                _ => false,
            };
            if visibility_changed {
                if let Store::Mysql(tx, 2) = store {
                    crate::repository::profile_notifications::invalidate(tx, &recipients)?;
                }
            }
            store.remember(uid, key, hash.as_ref().to_vec(), response.clone())?;
            Ok(response)
        })?;
        if !recipients.is_empty() {
            events.publish(&recipients);
        }
        Ok(reply)
    }
}

fn group_id(id: i64) -> Result<i32> {
    i32::try_from(id)
        .ok()
        .filter(|v| *v > 0)
        .ok_or(ErrorCode::InvalidArgument)
}

fn role(room: &Room, uid: i32) -> i32 {
    if room.meta.owner_id == uid {
        rl::GroupRole::Owner as i32
    } else {
        rl::GroupRole::Member as i32
    }
}

fn check(store: &mut Store<'_>, id: i32, uid: i32, write: bool) -> Result<Room> {
    let room = store.get(id, write)?;
    store.membership(id, uid)?.ok_or(ErrorCode::NotMember)?;
    Ok(room)
}

fn write(store: &mut Store<'_>, user: &rl::User, request: Request) -> Result<Response> {
    let uid = user.user_id;
    let now = unix_millis();
    let member = Member {
        user: uid,
        nickname: user.nickname.clone(),
        time: now,
        muted: false,
    };
    match request {
        Request::CreateGroup(input) => {
            let policy = match rl::JoinPolicy::try_from(input.join_policy) {
                Ok(rl::JoinPolicy::Unspecified) => rl::JoinPolicy::Approval,
                Ok(policy) => policy,
                Err(_) => return Err(ErrorCode::InvalidArgument),
            };
            let name = input.name.trim();
            let description = input.description.trim();
            if !super::profile_service::valid_display_name(name)
                || !input.avatar_file_id.is_empty()
                || description.chars().count() > 256
                || description.chars().any(|c| (c.is_control() && c != '\n')
                    || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}'))
            {
                return Err(ErrorCode::InvalidArgument);
            }
            if store.list(uid)?.len() >= MAX_GROUPS {
                return Err(ErrorCode::Conflict);
            }
            if !input.avatar_jpeg.is_empty() {
                if input.avatar_jpeg.len() > 256 * 1024 {
                    return Err(ErrorCode::FileTooLarge);
                }
                crate::repository::file_repository::avatar::validate(&input.avatar_jpeg)?;
            }
            let room = store.create(
                uid,
                name.into(),
                description.into(),
                input.avatar_jpeg,
                policy as i32,
            )?;
            store.join(&room, member)?;
            Ok(Response::CreateGroup(rl::CreateGroupResponse {
                group: Some(room.meta),
            }))
        }
        Request::UpdateGroup(input) => {
            let mut room = check(store, input.group_id, uid, true)?;
            if uid != room.meta.owner_id {
                return Err(ErrorCode::PermissionDenied);
            }
            if input.name.is_none() && input.avatar_jpeg.is_none() && input.join_policy.is_none() {
                return Err(ErrorCode::InvalidArgument);
            }
            if let Some(name) = input.name {
                if !super::profile_service::valid_display_name(name.trim()) {
                    return Err(ErrorCode::InvalidArgument);
                }
                room.meta.name = name.trim().to_string();
            }
            if let Some(policy) = input.join_policy {
                if !matches!(
                    rl::JoinPolicy::try_from(policy),
                    Ok(rl::JoinPolicy::Open | rl::JoinPolicy::Approval)
                ) {
                    return Err(ErrorCode::InvalidArgument);
                }
                room.meta.join_policy = policy;
            }
            if let Some(image) = input.avatar_jpeg {
                if image.len() > 256 * 1024 {
                    return Err(ErrorCode::FileTooLarge);
                }
                if !image.is_empty() {
                    crate::repository::file_repository::avatar::validate(&image)?;
                }
                store.set_avatar(&mut room, image)?;
            }
            if room.meta.join_policy() == rl::JoinPolicy::Open {
                // Opening a room never admits people who haven't explicitly joined it.
                store.close_requests(input.group_id, None)?;
            }
            store.save(room)?;
            Ok(Response::UpdateGroup(rl::UpdateGroupResponse {
                group: Some(store.get(input.group_id, false)?.meta),
            }))
        }
        Request::DecideJoin(input) => {
            let id = input.group_id;
            let accept = input.accept.ok_or(ErrorCode::InvalidArgument)?;
            if input.application_id <= 0 {
                return Err(ErrorCode::InvalidArgument);
            }
            if accept {
                store.lock_applicant(id, input.application_id, uid)?;
            }
            let room = check(store, id, uid, true)?;
            if room.meta.owner_id != uid {
                return Err(ErrorCode::PermissionDenied);
            }
            if room.meta.join_policy() != rl::JoinPolicy::Approval {
                return Err(ErrorCode::Conflict);
            }
            let mut app = store
                .requests(id)?
                .into_iter()
                .find(|a| a.application_id == input.application_id)
                .ok_or(ErrorCode::NotFound)?;
            let applicant = app.applicant.as_ref().ok_or(ErrorCode::Internal)?;
            if accept {
                let target = applicant.user_id;
                if store.membership(id, target)?.is_some()
                    || store.members(id)?.len() >= MAX_MEMBERS
                    || store.list(target)?.len() >= MAX_GROUPS
                {
                    return Err(ErrorCode::Conflict);
                }
                store.join(
                    &room,
                    Member {
                        user: target,
                        nickname: applicant.nickname.clone(),
                        time: now,
                        muted: false,
                    },
                )?;
            }
            store.close_requests(id, Some(input.application_id))?;
            store.save(room)?;
            app.state = if accept {
                rl::JoinState::Accepted
            } else {
                rl::JoinState::Rejected
            } as i32;
            app.updated_at = now;
            Ok(Response::DecideJoin(rl::DecideJoinResponse {
                application: Some(app),
            }))
        }
        Request::JoinGroup(input) => {
            let id = input.group_id;
            let room = store.get(id, true)?;
            let members = store.members(id)?;
            if members.iter().any(|m| m.user == uid)
                || members.len() >= MAX_MEMBERS
                || store.list(uid)?.len() >= MAX_GROUPS
            {
                return Err(ErrorCode::Conflict);
            }
            if room.meta.join_policy() == rl::JoinPolicy::Approval {
                let application = store.apply(id, member)?;
                store.save(room)?;
                return Ok(Response::JoinGroup(rl::JoinGroupResponse {
                    application: Some(application),
                }));
            }
            let application_id = store.join(&room, member)?;
            store.save(room)?;
            Ok(Response::JoinGroup(rl::JoinGroupResponse {
                application: Some(rl::JoinApplication {
                    application_id,
                    group_id: id,
                    applicant: Some(user.clone()),
                    state: rl::JoinState::Accepted as i32,
                    updated_at: now,
                }),
            }))
        }
        Request::LeaveGroup(input) => {
            let room = check(store, input.group_id, uid, true)?;
            if room.meta.owner_id == uid {
                return Err(ErrorCode::PermissionDenied);
            }
            store.leave(&room, Some(uid))?;
            store.save(room)?;
            Ok(Response::LeaveGroup(rl::LeaveGroupResponse {}))
        }
        Request::DissolveGroup(input) => {
            let mut room = check(store, input.group_id, uid, true)?;
            if room.meta.owner_id != uid {
                return Err(ErrorCode::PermissionDenied);
            }
            store.close_requests(input.group_id, None)?;
            store.leave(&room, None)?;
            room.meta.dissolved = true;
            store.save(room)?;
            Ok(Response::DissolveGroup(rl::DissolveGroupResponse {}))
        }
        Request::SetMute(input) => {
            let id = group_id(input.conversation_id)?;
            let value = input.muted.ok_or(ErrorCode::InvalidArgument)?;
            check(store, id, uid, true)?;
            store.mute(id, uid, value)?;
            Ok(Response::SetMute(rl::SetMuteResponse {
                conversation: Some(conversation(id, value)),
            }))
        }
        Request::SendMessage(input) => {
            let id = group_id(input.conversation_id)?;
            let mut room = check(store, id, uid, true)?;
            room.last = room.last.checked_add(1).ok_or(ErrorCode::Unavailable)?;
            let key = Some(rl::MessageKey {
                conversation_id: input.conversation_id,
                message_id: room.last,
            });
            store.append(
                id,
                room.last,
                rl::ChatMessage {
                    key,
                    sender_id: uid,
                    created_at: now,
                    client_message_id: input.client_message_id.clone(),
                    body: input.body,
                    ..Default::default()
                },
            )?;
            store.save(room)?;
            Ok(Response::SendMessage(rl::SendMessageResponse {
                key,
                created_at: now,
                client_message_id: input.client_message_id,
                state: rl::SendState::Sent as i32,
                ..Default::default()
            }))
        }
        _ => Err(ErrorCode::UnsupportedMethod),
    }
}

fn conversation(id: i32, muted: bool) -> rl::Conversation {
    rl::Conversation {
        conversation_id: id.into(),
        r#type: rl::ConversationType::Group as i32,
        peer: Some(rl::conversation::Peer::GroupId(id)),
        muted,
        ..Default::default()
    }
}

// Untrusted cursors are exclusive positions, never credentials. Check membership on every read.
fn cursor(uid: i32, id: i32, position: i64) -> Vec<u8> {
    [
        uid.to_be_bytes().as_slice(),
        id.to_be_bytes().as_slice(),
        position.to_be_bytes().as_slice(),
    ]
    .concat()
}

fn bounds(
    page: Option<rl::PageRequest>,
    uid: i32,
    id: i32,
    maximum: usize,
    initial: i64,
) -> Result<(usize, i64)> {
    let page = page.unwrap_or_default();
    let limit = if page.limit == 0 {
        maximum
    } else {
        (page.limit as usize).min(maximum)
    };
    let bytes = page.cursor;
    if bytes.is_empty() {
        return Ok((limit, initial));
    }
    let value = i64::from_be_bytes(
        bytes
            .get(8..)
            .and_then(|s| s.try_into().ok())
            .ok_or(ErrorCode::InvalidArgument)?,
    );
    if value <= 0 || bytes != cursor(uid, id, value) {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok((limit, value))
}

fn batch<T>(
    mut records: Vec<T>,
    page: Option<rl::PageRequest>,
    uid: i32,
    id: i32,
    max: usize,
) -> Result<(Vec<T>, Option<rl::PageInfo>)> {
    let (limit, offset) = bounds(page, uid, id, max, 0)?;
    let start = usize::try_from(offset).map_err(|_| ErrorCode::InvalidArgument)?;
    if start > records.len() {
        return Err(ErrorCode::CursorExpired);
    }
    let has_more = records.len() - start > limit;
    records.drain(..start);
    records.truncate(limit);
    let next_cursor = if has_more {
        cursor(uid, id, (start + limit) as i64)
    } else {
        vec![]
    };
    Ok((
        records,
        Some(rl::PageInfo {
            has_more,
            next_cursor,
        }),
    ))
}

fn live(pagination: Option<rl::SnapshotPage>) -> Result<Option<rl::PageRequest>> {
    let value = pagination.unwrap_or_default();
    if !value.snapshot_id.is_empty() {
        return Err(ErrorCode::CursorExpired);
    }
    Ok(value.page)
}

fn read(store: &mut Store<'_>, uid: i32, request: Request) -> Result<Response> {
    match request {
        Request::ListGroups(input) => {
            let (entries, page) = batch(
                store.list(uid)?,
                live(input.pagination)?,
                uid,
                0,
                MAX_GROUPS,
            )?;
            let muted_group_ids = entries
                .iter()
                .filter_map(|(group, muted)| muted.then_some(group.group_id))
                .collect();
            let mut groups: Vec<_> = entries.into_iter().map(|(group, _)| group).collect();
            if !groups.is_empty() {
                store.counts(uid, &mut groups)?;
            }
            Ok(Response::ListGroups(rl::ListGroupsResponse {
                groups,
                page,
                muted_group_ids,
                watching: input.watch_changes,
            }))
        }
        Request::GetGroup(input) => {
            let room = check(store, input.group_id, uid, false)?;
            Ok(Response::GetGroup(rl::GetGroupResponse {
                my_role: role(&room, uid),
                avatar_jpeg: if input.include_avatar {
                    store.avatar(&room)?
                } else {
                    vec![]
                },
                group: Some(room.meta),
            }))
        }
        Request::ListJoinApplications(input) => {
            let id = input.group_id;
            let room = check(store, id, uid, false)?;
            if uid != room.meta.owner_id {
                return Err(ErrorCode::PermissionDenied);
            }
            let (applications, page) =
                batch(store.requests(id)?, live(input.pagination)?, uid, id, 128)?;
            Ok(Response::ListJoinApplications(
                rl::ListJoinApplicationsResponse { applications, page },
            ))
        }
        Request::ListMembers(input) => {
            let id = input.group_id;
            let room = check(store, id, uid, false)?;
            let (rows, page) = batch(store.roster(id)?, input.page, uid, -id - 1, MAX_MEMBERS)?;
            let members = rows
                .into_iter()
                .map(|(user, joined_at)| rl::GroupMember {
                    role: role(&room, user.user_id),
                    user: Some(user),
                    joined_at,
                })
                .collect();
            Ok(Response::ListMembers(rl::ListMembersResponse {
                members,
                page,
            }))
        }
        Request::GetHistory(input) => {
            let id = group_id(input.conversation_id)?;
            check(store, id, uid, false)?;
            let (limit, before) = bounds(live(input.pagination)?, uid, id, 64, i64::MAX)?;
            let (mut messages, has_more, has_newer) = crate::repository::history::window(
                input.seek,
                (before != i64::MAX).then_some(before),
                limit,
                |pos, newer, n| store.history(id, uid, pos, newer, n),
            )?;
            store.receipts(id, uid, &mut messages)?;
            if !input.include_media {
                for message in &mut messages {
                    let body = message.body.take().ok_or(ErrorCode::Internal)?;
                    message.body = Some(crate::repository::history::display(body, false)?);
                }
            }
            let next_cursor = if has_more {
                cursor(
                    uid,
                    id,
                    messages[0].key.ok_or(ErrorCode::Internal)?.message_id,
                )
            } else {
                vec![]
            };
            Ok(Response::GetHistory(rl::GetHistoryResponse {
                has_newer,
                messages,
                page: Some(rl::PageInfo {
                    next_cursor,
                    has_more,
                }),
            }))
        }
        _ => Err(ErrorCode::UnsupportedMethod),
    }
}
