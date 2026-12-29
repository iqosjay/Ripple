use crate::{bytes, projection, request, utf8, Result};
use jni::{
    objects::{JByteArray, JClass, JLongArray, JObject},
    sys::jboolean,
    JNIEnv,
};
use ripple_client_core::{
    rl::{download_chunk_request::Source, MessageKey},
    room_conversation, Status,
};

const MEDIA_LIMIT: i32 = 16 * 1024 * 1024;

// Java action numbers are local UI commands. Wire IDs follow the RL declaration.
fn action(value: i32) -> Result<i32> {
    use ripple_client_core::rl::Method;
    let method = match value {
        30 => Method::ListContacts,
        31 => Method::RequestContact,
        32 => Method::DecideContact,
        33 => Method::RemoveContact,
        34 => Method::SetContactRemark,
        40 => Method::CreateGroup,
        41 => Method::GetGroup,
        42 => Method::ListGroups,
        43 => Method::ListMembers,
        44 => Method::JoinGroup,
        45 => Method::ListJoinApplications,
        46 => Method::DecideJoin,
        47 => Method::LeaveGroup,
        48 => Method::DissolveGroup,
        49 => Method::UpdateGroup,
        50 => Method::ListConversations,
        51 => Method::SetMute,
        52 => Method::SyncDialogs,
        60 => Method::SendMessage,
        61 => Method::GetHistory,
        62 => Method::DeleteMessages,
        63 => Method::ClearPrivateHistory,
        70 => Method::ReportDelivered,
        71 => Method::ReportRead,
        _ => return Err(Status::Invalid.into()),
    };
    Ok(method as i32)
}

fn ids(env: &JNIEnv, input: JLongArray) -> Result<Vec<i64>> {
    if input.is_null() {
        return Ok(Vec::new());
    }
    let len = env.get_array_length(&input)?;
    if len > 256 {
        return Err(Status::Invalid.into());
    }
    let mut result = vec![0; len as usize];
    if len != 0 {
        env.get_long_array_region(input, 0, &mut result)?;
    }
    Ok(result)
}

fn operation(env: &JNIEnv, input: JByteArray) -> Result<Vec<u8>> {
    if input.is_null() {
        return Ok(Vec::new());
    }
    bytes(env, input, 16)
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeDirect"]
pub extern "system" fn ripple_direct(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    method: i32,
    peer: i32,
    key: JByteArray,
    text: JByteArray,
    cursor: JByteArray,
    messages: JLongArray,
    everyone: jboolean,
    around: i64,
    after: i64,
    output: JObject,
) -> i32 {
    request(handle, |s| {
        if output.is_null() {
            return Err(Status::Invalid.into());
        }
        let reply = s.client.direct(
            action(method)?,
            peer,
            &operation(&env, key)?,
            &utf8(&env, text, 4096)?,
            &bytes(&env, cursor, 20)?,
            &ids(&env, messages)?,
            everyone != 0,
            around,
            after,
        )?;
        projection::direct(&mut env, &output, peer, reply, s.client.message_issues())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeGroup"]
pub extern "system" fn ripple_group(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    method: i32,
    id: i32,
    key: JByteArray,
    text: JByteArray,
    cursor: JByteArray,
    description: JByteArray,
    avatar: JByteArray,
    around: i64,
    after: i64,
    policy: i32,
    change_avatar: jboolean,
    application: i64,
    accept: jboolean,
    read_ids: JLongArray,
    output: JObject,
) -> i32 {
    request(handle, |s| {
        if output.is_null() {
            return Err(Status::Invalid.into());
        }
        let read_ids = ids(&env, read_ids)?;
        let options = ripple_client_core::GroupOptions {
            policy: match policy {
                0 => None,
                value => Some(crate::rl::JoinPolicy::try_from(value).map_err(|_| Status::Invalid)?),
            },
            change_avatar: change_avatar != 0,
            decision: (application > 0).then_some((application, accept != 0)),
            read_ids: &read_ids,
        };
        let reply = s.client.group_with(
            action(method)?,
            id,
            &operation(&env, key)?,
            &utf8(&env, text, 4096)?,
            &bytes(&env, cursor, 128)?,
            &utf8(&env, description, 1024)?,
            &bytes(&env, avatar, 256 * 1024)?,
            around,
            after,
            options,
        )?;
        projection::group(&mut env, &output, reply)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSetContactRemark"]
pub extern "system" fn set_contact_remark(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    peer: i32,
    remark: JByteArray,
) -> i32 {
    request(handle, |s| {
        Ok(s.client
            .set_contact_remark(peer, &utf8(&env, remark, 128)?)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeContacts"]
pub extern "system" fn ripple_contacts(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    method: i32,
    id: i64,
    key: JByteArray,
    accept: jboolean,
    output: JObject,
) -> i32 {
    request(handle, |s| {
        if output.is_null() {
            return Err(Status::Invalid.into());
        }
        let reply = s
            .client
            .contacts(action(method)?, id, &operation(&env, key)?, accept != 0)?;
        projection::contacts(&mut env, &output, s.client.user_id(), reply)
    })
}

fn dialog_flag_mask(dirty: i32) -> i32 {
    // DialogSync also tracks TEXT and VISIBILITY here. Their values travel separately
    // as optional draft text and hidden_through, outside the three boolean flags.
    dirty & 0b111
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeDialogs"]
pub extern "system" fn ripple_dialogs(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    room: i32,
    revision: i64,
    draft: JByteArray,
    mask: i32,
    flags: i32,
    hidden_through: i64,
    output: JObject,
) -> i32 {
    request(handle, |s| {
        if output.is_null() {
            return Err(Status::Invalid.into());
        }
        // null leaves the draft untouched. Empty text explicitly clears it.
        let draft = (!draft.is_null())
            .then(|| utf8(&env, draft, 16384))
            .transpose()?;
        let reply = s.client.dialogs(
            room,
            revision,
            draft.as_deref(),
            dialog_flag_mask(mask),
            flags,
            hidden_through,
        )?;
        projection::dialogs(&mut env, &output, s.client.user_id(), reply)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSendMedia"]
pub extern "system" fn ripple_send_media(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    peer: i32,
    id: JByteArray,
    data: JByteArray,
    mime: JByteArray,
    width: i32,
    height: i32,
    duration_ms: i64,
) -> i32 {
    request(handle, |s| {
        let id = bytes(&env, id, 16)?;
        let mime = utf8(&env, mime, 32)?;
        let data = bytes(&env, data, MEDIA_LIMIT)?;
        s.client
            .send_media(peer, &id, &data, &mime, width, height, duration_ms)?;
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeDownload"]
pub extern "system" fn ripple_download(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    peer: i32,
    message_id: i64,
    user_id: i32,
    file_id: JByteArray,
    digest: JByteArray,
    data: JByteArray,
) -> i32 {
    request(handle, |s| {
        if data.is_null() {
            return Err(Status::Invalid.into());
        }
        let size = env.get_array_length(&data)?;
        let source = match (user_id, message_id) {
            (1.., 0) if size <= 1024 * 1024 => Source::UserId(user_id),
            (0, 1..) if size <= MEDIA_LIMIT => {
                let conversation_id = room_conversation(s.client.user_id(), peer);
                if conversation_id <= 0 {
                    return Err(Status::Invalid.into());
                }
                Source::Message(MessageKey {
                    conversation_id,
                    message_id,
                })
            }
            _ => return Err(Status::Invalid.into()),
        };
        let file_id = bytes(&env, file_id, 16)?;
        let digest = bytes(&env, digest, 32)?;
        let payload = s
            .client
            .download(source, &file_id, &digest, size as usize)?;
        if payload.len() != size as usize {
            return Err(Status::Protocol.into());
        }
        // SAFETY: jbyte and u8 have identical layout. No references escape this JNI copy.
        let signed = unsafe { std::slice::from_raw_parts(payload.as_ptr().cast(), payload.len()) };
        env.set_byte_array_region(data, 0, signed)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::dialog_flag_mask;

    #[test]
    fn local_draft_and_visibility_changes_leave_only_the_wire_flags() {
        const TEXT: i32 = 8;
        const VISIBILITY: i32 = 16;
        assert_eq!(dialog_flag_mask(TEXT), 0);
        // Dismissing clears the draft, hides history, unpins and unarchives the dialog.
        assert_eq!(dialog_flag_mask(TEXT | VISIBILITY | 1 | 4), 1 | 4);
        for flags in 0..=7 {
            for local in [0, TEXT, VISIBILITY, TEXT | VISIBILITY] {
                assert_eq!(dialog_flag_mask(flags | local), flags);
            }
        }
    }
}
