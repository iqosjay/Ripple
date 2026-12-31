//! Convert one validated reply into Java records on the calling thread.
//! Bound the JNI local reference table per row, including long pages of media messages.
use crate::Result;
use jni::objects::JValueGen::{Bool, Int, Long, Object};
use jni::{
    objects::{JByteArray, JLongArray, JObject},
    JNIEnv,
};
use ripple_client_core::{
    conversation,
    rl::{self, conversation::Peer, message_body::Content, response::Payload},
    MessageIssues, ProfileChanges, Status,
};

pub fn profile_changes<'local>(
    env: &JNIEnv<'local>,
    changes: ProfileChanges,
) -> Result<JLongArray<'local>> {
    // One local reference for the entire bounded batch. The first word is the access flag.
    let mut data = Vec::with_capacity(1 + 2 * changes.revisions.len());
    data.push(i64::from(changes.access_changed));
    for (id, revision) in changes.revisions {
        data.extend([i64::from(id), revision]);
    }
    let array = env.new_long_array(i32::try_from(data.len()).map_err(|_| Status::Protocol)?)?;
    env.set_long_array_region(&array, 0, &data)?;
    Ok(array)
}

pub fn profile<'local>(env: &mut JNIEnv<'local>, user: &rl::User) -> Result<JObject<'local>> {
    let nickname = env.byte_array_from_slice(user.nickname.as_bytes())?;
    let bio = env.byte_array_from_slice(user.bio.as_bytes())?;
    let gender = env.byte_array_from_slice(user.gender.as_bytes())?;
    let id = env.byte_array_from_slice(&user.avatar_file_id)?;
    let size = user.avatar.as_ref().map_or(0, |f| f.size_bytes);
    let digest =
        env.byte_array_from_slice(user.avatar.as_ref().map_or(&[], |f| f.sha256.as_slice()))?;
    Ok(env.new_object(
        "com/roy/android/ripple/core/RippleClient$Profile",
        "(I[BJ[B[BI[B[B)V",
        &[
            Int(user.user_id),
            Object(&nickname),
            Long(user.revision),
            Object(&id),
            Object(&digest),
            Int(i32::try_from(size).map_err(|_| Status::Protocol)?),
            Object(&bio),
            Object(&gender),
        ],
    )?)
}

pub fn contacts(env: &mut JNIEnv, output: &JObject, viewer: i32, reply: Payload) -> Result<()> {
    let list = match reply {
        Payload::ListContacts(list) => list,
        Payload::RequestContact(_) | Payload::DecideContact(_) => return Ok(()),
        _ => return Err(Status::Protocol.into()),
    };
    for row in list.contacts {
        env.with_local_frame(10, |env| -> Result<()> {
            let peer = profile(env, row.peer.as_ref().ok_or(Status::Protocol)?)?;
            let incoming = row.target_id == viewer;
            let remark = env.new_string(&row.remark)?;
            let pending = row.state() == rl::ContactState::Pending;
            env.call_method(
                output,
                "add",
                "(JLcom/roy/android/ripple/core/RippleClient$Profile;ZZLjava/lang/String;)V",
                &[
                    Long(row.application_id),
                    Object(&peer),
                    Bool(incoming.into()),
                    Bool(pending.into()),
                    Object(&remark),
                ],
            )?;
            Ok(())
        })?;
    }
    Ok(())
}

fn dialog_room(viewer: i32, id: i64) -> Result<i32> {
    let high = (id >> 32) as i32;
    let low = id as i32;
    if id <= 0 || low <= 0 {
        return Err(Status::Protocol.into());
    }
    if high == 0 {
        return Ok(-low);
    }
    let peer = if high == viewer { low } else { high };
    if id != conversation(viewer, peer) {
        return Err(Status::Protocol.into());
    }
    Ok(peer)
}

pub fn dialogs(env: &mut JNIEnv, output: &JObject, viewer: i32, reply: Payload) -> Result<()> {
    let Payload::SyncDialogs(page) = reply else {
        return Err(Status::Protocol.into());
    };
    for row in page.dialogs {
        env.with_local_frame(4, |env| -> Result<()> {
            let room = dialog_room(viewer, row.conversation_id)?;
            let draft = env.byte_array_from_slice(row.draft.as_bytes())?;
            let flags = i32::from(row.pinned)
                | (i32::from(row.muted) << 1)
                | (i32::from(row.archived) << 2);
            env.call_method(
                output,
                "addDialog",
                "(IJ[BIJZZ)V",
                &[
                    Int(room),
                    Long(row.revision),
                    Object(&draft),
                    Int(flags),
                    Long(row.hidden_through),
                    Bool(page.more.into()),
                    Bool(page.conflict.into()),
                ],
            )?;
            Ok(())
        })?;
    }
    Ok(())
}

fn next(env: &mut JNIEnv, output: &JObject, history: &rl::GetHistoryResponse) -> Result<()> {
    let cursor = history
        .page
        .as_ref()
        .map_or(&[][..], |p| p.next_cursor.as_slice());
    let cursor = env.byte_array_from_slice(cursor)?;
    env.call_method(
        output,
        "next",
        "([BZ)V",
        &[Object(&cursor), Bool(history.has_newer.into())],
    )?;
    Ok(())
}

fn body(message: &rl::ChatMessage) -> Result<&Content> {
    message
        .body
        .as_ref()
        .and_then(|b| b.content.as_ref())
        .ok_or(Status::Protocol.into())
}

fn message_id(message: &rl::ChatMessage) -> Result<i64> {
    Ok(message.key.as_ref().ok_or(Status::Protocol)?.message_id)
}

pub(crate) fn message<'local>(
    env: &mut JNIEnv<'local>,
    item: &rl::ChatMessage,
    issue: i32,
) -> Result<JObject<'local>> {
    let mut text = JByteArray::default();
    let mut mime = JByteArray::default();
    let mut digest = JByteArray::default();
    let mut file_id = JByteArray::default();
    let (mut width, mut height, mut duration, mut size) = (0, 0, 0, 0);
    let (mut call_kind, mut call_result) = (0, 0);
    let file = match body(item)? {
        Content::Text(content) => {
            if issue == 0 {
                text = env.byte_array_from_slice(content.text.as_bytes())?;
            }
            None
        }
        Content::Image(image) => {
            width = i32::try_from(image.width).map_err(|_| Status::Protocol)?;
            height = i32::try_from(image.height).map_err(|_| Status::Protocol)?;
            Some(image.image.as_ref().ok_or(Status::Protocol)?)
        }
        Content::Audio(audio) => {
            duration = i64::try_from(audio.duration_ms).map_err(|_| Status::Protocol)?;
            Some(audio.file.as_ref().ok_or(Status::Protocol)?)
        }
        Content::File(file) => Some(file),
        Content::Call(call) => {
            call_kind = call.kind;
            call_result = call.result;
            duration = i64::try_from(call.duration_ms).map_err(|_| Status::Protocol)?;
            None
        }
        _ => return Err(Status::Protocol.into()),
    };
    if let Some(file) = file {
        mime = env.byte_array_from_slice(file.mime_type.as_bytes())?;
        digest = env.byte_array_from_slice(&file.sha256)?;
        file_id = env.byte_array_from_slice(&file.file_id)?;
        size = i64::try_from(file.size_bytes).map_err(|_| Status::Protocol)?;
    }
    let read = item
        .my_receipt
        .as_ref()
        .is_some_and(|r| r.read_at.is_some())
        || item.author_summary.as_ref().is_some_and(|r| r.read != 0);
    let delivered = item
        .author_summary
        .as_ref()
        .is_some_and(|r| r.delivered != 0);
    let operation = env.byte_array_from_slice(&item.client_message_id)?;
    Ok(env.new_object(
        "com/roy/android/ripple/core/RippleClient$Message",
        "(JJI[B[BIIJJ[B[BZZ[BIIIII)V",
        &[
            Long(message_id(item)?),
            Long(item.created_at),
            Int(item.sender_id),
            Object(&text),
            Object(&mime),
            Int(width),
            Int(height),
            Long(duration),
            Long(size),
            Object(&file_id),
            Object(&digest),
            Bool(read.into()),
            Bool(delivered.into()),
            Object(&operation),
            Int(item.author_summary.map_or(0, |s| s.read as i32)),
            Int(item.author_summary.map_or(0, |s| s.recipients as i32)),
            Int(call_kind),
            Int(call_result),
            Int(issue),
        ],
    )?)
}

fn add_message(
    env: &mut JNIEnv,
    output: &JObject,
    peer: i32,
    revision: i64,
    unread: i32,
    row: &rl::ChatMessage,
    issues: &MessageIssues,
) -> Result<()> {
    env.with_local_frame(12, |env| {
        let item = message(env, row, issues.get(row).map_or(0, |issue| issue as i32))?;
        env.call_method(
            output,
            "add",
            "(IJILcom/roy/android/ripple/core/RippleClient$Message;)V",
            &[Int(peer), Long(revision), Int(unread), Object(&item)],
        )?;
        Ok(())
    })
}

pub fn direct(
    env: &mut JNIEnv,
    output: &JObject,
    peer: i32,
    reply: Payload,
    issues: &MessageIssues,
) -> Result<()> {
    match reply {
        Payload::ListConversations(page) => {
            for row in page.conversations {
                let Some(Peer::UserId(peer)) = row.peer else {
                    return Err(Status::Protocol.into());
                };
                let unread = i32::try_from(row.unread_count).map_err(|_| Status::Protocol)?;
                add_message(
                    env,
                    output,
                    peer,
                    row.revision,
                    unread,
                    row.last_message.as_ref().ok_or(Status::Protocol)?,
                    issues,
                )?;
            }
        }
        Payload::GetHistory(page) => {
            for row in &page.messages {
                add_message(env, output, peer, 0, 0, row, issues)?;
            }
            next(env, output, &page)?;
        }
        Payload::SendMessage(result) => {
            if result.state == rl::SendState::Accepted as i32 {
                env.call_method(output, "accept", "()V", &[])?;
            }
        }
        Payload::ReportRead(_) | Payload::DeleteMessages(_) | Payload::ClearPrivateHistory(_) => {}
        _ => return Err(Status::Protocol.into()),
    }
    Ok(())
}

fn add_group(env: &mut JNIEnv, output: &JObject, group: &rl::Group, avatar: &[u8]) -> Result<()> {
    env.with_local_frame(8, |env| {
        let name = env.byte_array_from_slice(group.name.as_bytes())?;
        let description = env.byte_array_from_slice(group.description.as_bytes())?;
        let id = env.byte_array_from_slice(&group.avatar_file_id)?;
        let avatar = env.byte_array_from_slice(avatar)?;
        env.call_method(
            output,
            "addGroup",
            "(II[BJ[B[B[BIII)V",
            &[
                Int(group.group_id),
                Int(group.owner_id),
                Object(&name),
                Long(group.revision),
                Object(&description),
                Object(&id),
                Object(&avatar),
                Int(group.join_policy),
                Int(group.pending_count as i32),
                Int(group.unread_count as i32),
            ],
        )?;
        Ok(())
    })
}

fn application(
    env: &mut JNIEnv,
    output: &JObject,
    app: rl::JoinApplication,
    joining: bool,
) -> Result<()> {
    let user = app.applicant.ok_or(Status::Protocol)?;
    env.with_local_frame(4, |env| -> Result<()> {
        let nickname = env.byte_array_from_slice(user.nickname.as_bytes())?;
        env.call_method(
            output,
            "application",
            "(JI[BZ)V",
            &[
                Long(app.application_id),
                Int(user.user_id),
                Object(&nickname),
                Bool(joining.into()),
            ],
        )?;
        Ok(())
    })
}

pub fn group(env: &mut JNIEnv, output: &JObject, reply: Payload) -> Result<()> {
    match reply {
        Payload::CreateGroup(row) => add_group(
            env,
            output,
            row.group.as_ref().ok_or(Status::Protocol)?,
            &[],
        )?,
        Payload::GetGroup(row) => add_group(
            env,
            output,
            row.group.as_ref().ok_or(Status::Protocol)?,
            &row.avatar_jpeg,
        )?,
        Payload::ListGroups(page) => {
            let ids = env.new_int_array(page.muted_group_ids.len() as i32)?;
            if !page.muted_group_ids.is_empty() {
                env.set_int_array_region(&ids, 0, &page.muted_group_ids)?;
            }
            env.call_method(
                output,
                "settings",
                "(Z[I)V",
                &[Bool(page.watching.into()), Object(&ids)],
            )?;
            for row in page.groups {
                add_group(env, output, &row, &[])?;
            }
        }
        Payload::ListMembers(page) => {
            for row in page.members {
                env.with_local_frame(8, |env| -> Result<()> {
                    let user = row.user.ok_or(Status::Protocol)?;
                    let card = profile(env, &user)?;
                    env.call_method(
                        output,
                        "addMember",
                        "(Lcom/roy/android/ripple/core/RippleClient$Profile;)V",
                        &[Object(&card)],
                    )?;
                    Ok(())
                })?;
            }
        }
        Payload::GetHistory(page) => {
            for row in &page.messages {
                env.with_local_frame(12, |env| -> Result<()> {
                    let item = message(env, row, 0)?;
                    env.call_method(
                        output,
                        "addMessage",
                        "(Lcom/roy/android/ripple/core/RippleClient$Message;)V",
                        &[Object(&item)],
                    )?;
                    Ok(())
                })?;
            }
            next(env, output, &page)?;
        }
        Payload::ListJoinApplications(page) => {
            for app in page.applications {
                application(env, output, app, false)?;
            }
        }
        Payload::JoinGroup(reply) => {
            let app = reply.application.ok_or(Status::Protocol)?;
            if app.state() == rl::JoinState::Pending {
                application(env, output, app, true)?;
            }
        }
        Payload::UpdateGroup(row) => add_group(
            env,
            output,
            row.group.as_ref().ok_or(Status::Protocol)?,
            &[],
        )?,
        Payload::SetMute(_)
        | Payload::ReportRead(_)
        | Payload::DecideJoin(_)
        | Payload::LeaveGroup(_)
        | Payload::DissolveGroup(_)
        | Payload::SendMessage(_) => {}
        _ => return Err(Status::Protocol.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_ids_cover_both_participants_and_groups() {
        let id = conversation(12, 33);
        assert_eq!(dialog_room(12, id).unwrap(), 33);
        assert_eq!(dialog_room(33, id).unwrap(), 12);
        assert_eq!(dialog_room(12, 33).unwrap(), -33);
        for invalid in [id, 0, -1, 1 << 32, 1 << 31] {
            assert!(dialog_room(25, invalid).is_err());
        }
    }
}
