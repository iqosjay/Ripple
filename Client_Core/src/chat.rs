use super::*;
use pb::{get_history_request::Seek, message_body::Content, Method};
use ripple_wire::message_text::valid;
use std::collections::HashSet;

pub(crate) fn nickname(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 32
        && !name.chars().any(|c| c.is_control() || unsafe_direction(c))
}

fn unsafe_direction(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
}

pub(crate) fn valid_description(s: &str) -> bool {
    s.is_empty() || (valid(s, 1024) && s.chars().count() <= 256 && !s.chars().any(unsafe_direction))
}

fn page(limit: u32, cursor: &[u8]) -> Option<pb::SnapshotPage> {
    Some(pb::SnapshotPage {
        snapshot_id: vec![],
        page: Some(pb::PageRequest {
            limit,
            cursor: cursor.to_vec(),
        }),
    })
}

fn history(id: i64, private: bool, cursor: &[u8], around: i64, after: i64) -> Result<Input> {
    let seek = match (around, after, cursor.len()) {
        (0, 0, 0) => None,
        (0, 0, len) if len == if private { 20 } else { 16 } => None,
        (a, 0, 0) if a > 0 => Some(Seek::AroundMessageId(a)),
        (0, a, 0) if a > 0 => Some(Seek::AfterMessageId(a)),
        _ => return Err(Status::Invalid),
    };
    Ok(Input::GetHistory(pb::GetHistoryRequest {
        conversation_id: id,
        pagination: page(if private { 64 } else { 40 }, cursor),
        include_media: private,
        seek,
    }))
}

fn text_input(id: i64, op: &[u8], text: &str) -> Result<Input> {
    ensure(valid_uuid(op) && valid(text, 4096))?;
    Ok(send(
        id,
        op,
        Content::Text(pb::TextContent {
            text: text.into(),
            mentions: vec![],
        }),
    ))
}

pub(crate) fn send(id: i64, op: &[u8], content: Content) -> Input {
    Input::SendMessage(pb::SendMessageRequest {
        conversation_id: id,
        client_message_id: op.to_vec(),
        body: Some(pb::MessageBody {
            content: Some(content),
        }),
    })
}

pub(crate) fn check(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(Status::Protocol)
}

pub(crate) fn sent(v: &pb::SendMessageResponse, id: i64) -> bool {
    v.created_at > 0
        && v.key
            .is_some_and(|k| k.conversation_id == id && k.message_id > 0)
}

fn valid_ids(ids: &[i64]) -> bool {
    (1..=256).contains(&ids.len())
        && ids.iter().all(|i| *i > 0)
        && ids.iter().collect::<HashSet<_>>().len() == ids.len()
}

impl Client {
    pub fn set_contact_remark(&mut self, peer: i32, remark: &str) -> Result<()> {
        let remark = remark.trim();
        ensure(
            self.id > 0 && peer > 1 && peer != self.id && (remark.is_empty() || nickname(remark)),
        )?;
        match self.call(Input::SetContactRemark(pb::SetContactRemarkRequest {
            peer_id: peer,
            remark: remark.into(),
        }))? {
            Output::SetContactRemark(_) => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn contacts(&mut self, method: i32, id: i64, op: &[u8], accept: bool) -> Result<Output> {
        ensure(self.id > 0)?;
        let operation_id = op.to_vec();
        let input = match Method::try_from(method).map_err(|_| Status::Invalid)? {
            Method::ListContacts => Input::ListContacts(pb::ListContactsRequest {
                pagination: page(129, &[]),
                watch_changes: true,
            }),
            Method::RequestContact if valid_uuid(op) && id > 0 => {
                Input::RequestContact(pb::RequestContactRequest {
                    operation_id,
                    target_id: id.try_into().map_err(|_| Status::Invalid)?,
                })
            }
            Method::DecideContact if valid_uuid(op) && id > 0 => {
                Input::DecideContact(pb::DecideContactRequest {
                    operation_id,
                    application_id: id,
                    accept: Some(accept),
                })
            }
            _ => return Err(Status::Invalid),
        };
        let out = self.call(input)?;
        check(match &out {
            Output::ListContacts(v) => {
                v.contacts.len() <= 129
                    && !v.page.as_ref().is_some_and(|p| p.has_more)
                    && v.contacts.iter().all(|c| {
                        let peer = if c.target_id == self.id {
                            c.applicant_id
                        } else if c.applicant_id == self.id {
                            c.target_id
                        } else {
                            return false;
                        };
                        (c.remark.is_empty()
                            || (c.state() == pb::ContactState::Accepted && nickname(&c.remark)))
                            && c.application_id > 0
                            && peer > 0
                            && peer != self.id
                            && matches!(
                                c.state(),
                                pb::ContactState::Accepted | pb::ContactState::Pending
                            )
                            && c.peer.as_ref().is_some_and(|u| {
                                u.user_id == peer && nickname(&u.nickname) && valid_bio(&u.bio)
                            })
                    })
            }
            Output::RequestContact(v) => v.contact.as_ref().is_some_and(|c| {
                c.application_id > 0
                    && c.applicant_id == self.id
                    && i64::from(c.target_id) == id
                    && c.state() == pb::ContactState::Pending
            }),
            Output::DecideContact(v) => v.contact.as_ref().is_some_and(|c| {
                c.application_id == id
                    && c.target_id == self.id
                    && c.state()
                        == if accept {
                            pb::ContactState::Accepted
                        } else {
                            pb::ContactState::Rejected
                        }
            }),
            _ => false,
        })?;
        Ok(out)
    }

    pub fn dialogs(
        &mut self,
        room: i32,
        revision: i64,
        draft: Option<&str>,
        mask: i32,
        flags: i32,
        hidden_through: i64,
    ) -> Result<Output> {
        ensure(
            self.id > 0
                && revision >= 0
                && mask & !7 == 0
                && draft.is_none_or(|v| v.len() <= 16384),
        )?;
        let flag = |bit| (mask & bit != 0).then_some(flags & bit != 0);
        let id = if room > 0 {
            conversation(self.id, room)
        } else {
            -i64::from(room)
        };
        ensure(room != i32::MIN && (room == 0 || id > 0))?;
        let patch = (room != 0).then(|| pb::DialogPatch {
            conversation_id: id,
            expected_revision: revision,
            draft: draft.map(String::from),
            pinned: flag(1),
            muted: flag(2),
            archived: flag(4),
            hidden_through: (hidden_through >= -1).then_some(hidden_through),
        });
        let out = self.call(Input::SyncDialogs(pb::SyncDialogsRequest {
            after_revision: if room == 0 { revision } else { 0 },
            patch,
        }))?;
        let Output::SyncDialogs(v) = &out else {
            return Err(Status::Protocol);
        };
        check(if room == 0 {
            v.dialogs.len() <= 16 && !v.conflict && (!v.more || !v.dialogs.is_empty())
        } else {
            v.dialogs.len() == 1 && !v.more
        })?;
        let mut previous = revision;
        for d in &v.dialogs {
            let high = (d.conversation_id >> 32) as i32;
            let low = d.conversation_id as i32;
            let peer = if high == self.id { low } else { high };
            check(
                d.conversation_id > 0
                    && low > 0
                    && (high == 0 || d.conversation_id == conversation(self.id, peer))
                    && if room != 0 {
                        id == d.conversation_id
                    } else {
                        d.revision > previous
                    },
            )?;
            check(d.hidden_through >= -1 && d.draft.len() <= 16384)?;
            previous = d.revision;
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn direct(
        &mut self,
        method: i32,
        peer: i32,
        op: &[u8],
        text: &str,
        cursor: &[u8],
        ids: &[i64],
        everyone: bool,
        around: i64,
        after: i64,
    ) -> Result<Output> {
        let method = Method::try_from(method).map_err(|_| Status::Invalid)?;
        let id = conversation(self.id, peer);
        ensure(
            self.id > 0
                && (method == Method::ListConversations || id > 0)
                && (method == Method::GetHistory || (around == 0 && after == 0)),
        )?;
        let input = match method {
            Method::ListConversations => Input::ListConversations(pb::ListConversationsRequest {
                pagination: page(129, &[]),
            }),
            Method::GetHistory => history(id, true, cursor, around, after)?,
            Method::SendMessage => text_input(id, op, text)?,
            Method::ReportRead if valid_ids(ids) => Input::ReportRead(pb::ReportReadRequest {
                conversation_id: id,
                message_ids: ids.to_vec(),
            }),
            Method::ClearPrivateHistory
                if everyone && valid_uuid(op) && ids.len() == 1 && ids[0] > 0 =>
            {
                Input::ClearPrivateHistory(pb::ClearPrivateHistoryRequest {
                    conversation_id: id,
                    operation_id: op.to_vec(),
                    through_message_id: ids[0],
                })
            }
            Method::DeleteMessages if valid_ids(ids) && valid_uuid(op) => {
                Input::DeleteMessages(pb::DeleteMessagesRequest {
                    conversation_id: id,
                    operation_id: op.to_vec(),
                    message_ids: ids.to_vec(),
                    for_everyone: everyone,
                })
            }
            _ => return Err(Status::Invalid),
        };
        let out = self.call(input)?;
        self.validate_chat(&out, id, ids, true)?;
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn group(
        &mut self,
        method: i32,
        id: i32,
        op: &[u8],
        text: &str,
        cursor: &[u8],
        description: &str,
        avatar: &[u8],
        around: i64,
        after: i64,
    ) -> Result<Output> {
        let method = Method::try_from(method).map_err(|_| Status::Invalid)?;
        ensure(
            self.id > 0
                && (id > 0 || matches!(method, Method::ListGroups | Method::CreateGroup))
                && (method == Method::CreateGroup || (description.is_empty() && avatar.is_empty()))
                && (method == Method::GetHistory || (around == 0 && after == 0)),
        )?;
        let operation_id = op.to_vec();
        let room = i64::from(id);
        let input = match method {
            Method::ListGroups => Input::ListGroups(pb::ListGroupsRequest {
                pagination: page(64, &[]),
                watch_changes: true,
            }),
            Method::GetGroup => Input::GetGroup(pb::GetGroupRequest {
                group_id: id,
                include_avatar: true,
            }),
            Method::ListMembers => Input::ListMembers(pb::ListMembersRequest {
                group_id: id,
                page: Some(pb::PageRequest {
                    limit: 128,
                    cursor: vec![],
                }),
            }),
            Method::GetHistory => history(room, false, cursor, around, after)?,
            _ if !valid_uuid(op) => return Err(Status::Invalid),
            Method::CreateGroup => {
                ensure(
                    id == 0
                        && nickname(text)
                        && valid_description(description)
                        && avatar.len() <= 256 * 1024,
                )?;
                if !self.supports_group_profiles()
                    && (!description.is_empty() || !avatar.is_empty())
                {
                    return Err(Status::Unsupported);
                }
                Input::CreateGroup(pb::CreateGroupRequest {
                    operation_id,
                    name: text.into(),
                    join_policy: pb::JoinPolicy::Open as i32,
                    description: description.into(),
                    avatar_jpeg: avatar.to_vec(),
                    avatar_file_id: vec![],
                })
            }
            Method::JoinGroup => Input::JoinGroup(pb::JoinGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::LeaveGroup => Input::LeaveGroup(pb::LeaveGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::DissolveGroup => Input::DissolveGroup(pb::DissolveGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::SetMute if matches!(text, "0" | "1") => Input::SetMute(pb::SetMuteRequest {
                operation_id,
                conversation_id: room,
                muted: Some(text == "1"),
            }),
            Method::SendMessage => text_input(room, op, text)?,
            _ => return Err(Status::Invalid),
        };
        let out = self.call(input)?;
        self.validate_chat(&out, room, &[], false)?;
        Ok(out)
    }
}
