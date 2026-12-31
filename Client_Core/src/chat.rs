use super::*;
use ripple_wire::message_text::valid;
use rl::{get_history_request::Seek, message_body::Content, Method};
use std::collections::HashSet;

pub fn nickname(name: &str) -> bool {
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

fn page(limit: u32, cursor: &[u8]) -> Option<rl::SnapshotPage> {
    Some(rl::SnapshotPage {
        snapshot_id: vec![],
        page: Some(rl::PageRequest {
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
    Ok(Input::GetHistory(rl::GetHistoryRequest {
        conversation_id: id,
        pagination: page(if private { 64 } else { 40 }, cursor),
        include_media: true,
        seek,
    }))
}

fn text_input(id: i64, op: &[u8], text: &str) -> Result<Input> {
    ensure(valid_uuid(op) && valid(text, 4096))?;
    Ok(send(
        id,
        op,
        Content::Text(rl::TextContent {
            text: text.into(),
            mentions: vec![],
        }),
    ))
}

pub(crate) fn send(id: i64, op: &[u8], content: Content) -> Input {
    Input::SendMessage(rl::SendMessageRequest {
        allow_pending: false,
        conversation_id: id,
        client_message_id: op.to_vec(),
        body: Some(rl::MessageBody {
            content: Some(content),
        }),
    })
}

pub(crate) fn check(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(Status::Protocol)
}

pub(crate) fn sent(v: &rl::SendMessageResponse, id: i64) -> bool {
    v.state() == rl::SendState::Sent
        && v.created_at > 0
        && v.key
            .is_some_and(|k| k.conversation_id == id && k.message_id > 0)
}

pub(crate) fn send_result(v: &rl::SendMessageResponse, id: i64) -> bool {
    sent(v, id)
        || (is_private_chat(id)
            && v.state() == rl::SendState::Accepted
            && v.key.is_none()
            && v.created_at == 0
            && valid_uuid(&v.client_message_id))
}

fn valid_ids(ids: &[i64]) -> bool {
    (1..=256).contains(&ids.len())
        && ids.iter().all(|i| *i > 0)
        && ids.iter().collect::<HashSet<_>>().len() == ids.len()
}

#[derive(Default)]
pub struct GroupOptions<'a> {
    pub policy: Option<rl::JoinPolicy>,
    pub change_avatar: bool,
    pub decision: Option<(i64, bool)>,
    pub read_ids: &'a [i64],
}

impl Client {
    pub fn set_contact_remark(&mut self, peer: i32, remark: &str) -> Result<()> {
        let remark = remark.trim();
        ensure(
            self.user_id() > 0
                && peer > 1
                && peer != self.user_id()
                && (remark.is_empty() || nickname(remark)),
        )?;
        match self.call(Input::SetContactRemark(rl::SetContactRemarkRequest {
            peer_id: peer,
            remark: remark.into(),
        }))? {
            Output::SetContactRemark(_) => Ok(()),
            _ => Err(Status::Protocol),
        }
    }

    pub fn contacts(&mut self, method: i32, id: i64, op: &[u8], accept: bool) -> Result<Output> {
        ensure(self.user_id() > 0)?;
        let operation_id = op.to_vec();
        let input = match Method::try_from(method).map_err(|_| Status::Invalid)? {
            Method::ListContacts => Input::ListContacts(rl::ListContactsRequest {
                pagination: page(129, &[]),
                watch_changes: true,
            }),
            Method::RequestContact if valid_uuid(op) && id > 0 => {
                Input::RequestContact(rl::RequestContactRequest {
                    operation_id,
                    target_id: id.try_into().map_err(|_| Status::Invalid)?,
                })
            }
            Method::DecideContact if valid_uuid(op) && id > 0 => {
                Input::DecideContact(rl::DecideContactRequest {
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
                        let peer = if c.target_id == self.user_id() {
                            c.applicant_id
                        } else if c.applicant_id == self.user_id() {
                            c.target_id
                        } else {
                            return false;
                        };
                        (c.remark.is_empty()
                            || (c.state() == rl::ContactState::Accepted && nickname(&c.remark)))
                            && c.application_id > 0
                            && peer > 0
                            && peer != self.user_id()
                            && matches!(
                                c.state(),
                                rl::ContactState::Accepted | rl::ContactState::Pending
                            )
                            && c.peer.as_ref().is_some_and(|u| {
                                u.user_id == peer
                                    && nickname(&u.nickname)
                                    && valid_bio(&u.bio)
                                    && valid_gender(&u.gender)
                            })
                    })
            }
            Output::RequestContact(v) => v.contact.as_ref().is_some_and(|c| {
                c.application_id > 0
                    && c.applicant_id == self.user_id()
                    && i64::from(c.target_id) == id
                    && c.state() == rl::ContactState::Pending
            }),
            Output::DecideContact(v) => v.contact.as_ref().is_some_and(|c| {
                c.application_id == id
                    && c.target_id == self.user_id()
                    && c.state()
                        == if accept {
                            rl::ContactState::Accepted
                        } else {
                            rl::ContactState::Rejected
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
            self.user_id() > 0
                && revision >= 0
                && mask & !7 == 0
                && draft.is_none_or(|v| v.len() <= 16384),
        )?;
        let flag = |bit| (mask & bit != 0).then_some(flags & bit != 0);
        let id = room_conversation(self.user_id(), room);
        ensure(room != i32::MIN && (room == 0 || id > 0))?;
        let patch = (room != 0).then(|| rl::DialogPatch {
            conversation_id: id,
            expected_revision: revision,
            draft: draft.map(String::from),
            pinned: flag(1),
            muted: flag(2),
            archived: flag(4),
            hidden_through: (hidden_through >= -1).then_some(hidden_through),
        });
        let out = self.call(Input::SyncDialogs(rl::SyncDialogsRequest {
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
            let peer = if high == self.user_id() { low } else { high };
            check(
                d.conversation_id > 0
                    && low > 0
                    && (high == 0 || d.conversation_id == conversation(self.user_id(), peer))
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
        let id = conversation(self.user_id(), peer);
        ensure(
            self.user_id() > 0
                && (method == Method::ListConversations || id > 0)
                && (method == Method::GetHistory || (around == 0 && after == 0)),
        )?;
        let input = match method {
            Method::ListConversations => Input::ListConversations(rl::ListConversationsRequest {
                pagination: page(129, &[]),
            }),
            Method::GetHistory => history(id, true, cursor, around, after)?,
            Method::SendMessage => text_input(id, op, text)?,
            Method::ReportRead if valid_ids(ids) => Input::ReportRead(rl::ReportReadRequest {
                conversation_id: id,
                message_ids: ids.to_vec(),
            }),
            Method::ClearPrivateHistory
                if everyone && valid_uuid(op) && ids.len() == 1 && ids[0] > 0 =>
            {
                Input::ClearPrivateHistory(rl::ClearPrivateHistoryRequest {
                    conversation_id: id,
                    operation_id: op.to_vec(),
                    through_message_id: ids[0],
                })
            }
            Method::DeleteMessages if valid_ids(ids) && valid_uuid(op) => {
                Input::DeleteMessages(rl::DeleteMessagesRequest {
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
        self.group_with(
            method,
            id,
            op,
            text,
            cursor,
            description,
            avatar,
            around,
            after,
            GroupOptions::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn group_with(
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
        options: GroupOptions<'_>,
    ) -> Result<Output> {
        let method = Method::try_from(method).map_err(|_| Status::Invalid)?;
        ensure(
            self.user_id() > 0
                && (id > 0 || matches!(method, Method::ListGroups | Method::CreateGroup))
                && (method == Method::CreateGroup || description.is_empty())
                && (matches!(method, Method::CreateGroup | Method::UpdateGroup)
                    || avatar.is_empty())
                && (method == Method::GetHistory || (around == 0 && after == 0)),
        )?;
        let operation_id = op.to_vec();
        let room = i64::from(id);
        let input = match method {
            Method::ListGroups => Input::ListGroups(rl::ListGroupsRequest {
                pagination: page(64, &[]),
                watch_changes: true,
            }),
            Method::GetGroup => Input::GetGroup(rl::GetGroupRequest {
                group_id: id,
                include_avatar: true,
            }),
            Method::ListMembers => Input::ListMembers(rl::ListMembersRequest {
                group_id: id,
                page: Some(rl::PageRequest {
                    limit: 128,
                    cursor: vec![],
                }),
            }),
            Method::GetHistory => history(room, false, cursor, around, after)?,
            Method::ListJoinApplications => {
                Input::ListJoinApplications(rl::ListJoinApplicationsRequest {
                    group_id: id,
                    pagination: page(128, &[]),
                })
            }
            Method::ReportRead => {
                let ids = options.read_ids;
                ensure(
                    !ids.is_empty()
                        && ids.len() <= 64
                        && ids.iter().all(|&n| n > 0)
                        && ids.iter().collect::<HashSet<_>>().len() == ids.len(),
                )?;
                Input::ReportRead(rl::ReportReadRequest {
                    conversation_id: room,
                    message_ids: ids.to_vec(),
                })
            }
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
                Input::CreateGroup(rl::CreateGroupRequest {
                    operation_id,
                    name: text.into(),
                    join_policy: options.policy.unwrap_or(rl::JoinPolicy::Approval) as i32,
                    description: description.into(),
                    avatar_jpeg: avatar.to_vec(),
                    avatar_file_id: vec![],
                })
            }
            Method::UpdateGroup => {
                ensure(
                    (text.is_empty() || nickname(text))
                        && avatar.len() <= 256 * 1024
                        && (options.change_avatar || avatar.is_empty()),
                )?;
                Input::UpdateGroup(rl::UpdateGroupRequest {
                    group_id: id,
                    operation_id,
                    name: (!text.is_empty()).then(|| text.into()),
                    avatar_jpeg: options.change_avatar.then(|| avatar.to_vec()),
                    join_policy: options.policy.map(|p| p as i32),
                })
            }
            Method::DecideJoin => {
                let (application_id, accept) = options.decision.ok_or(Status::Invalid)?;
                ensure(application_id > 0)?;
                Input::DecideJoin(rl::DecideJoinRequest {
                    operation_id,
                    group_id: id,
                    application_id,
                    accept: Some(accept),
                })
            }
            Method::JoinGroup => Input::JoinGroup(rl::JoinGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::LeaveGroup => Input::LeaveGroup(rl::LeaveGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::DissolveGroup => Input::DissolveGroup(rl::DissolveGroupRequest {
                operation_id,
                group_id: id,
            }),
            Method::SetMute if matches!(text, "0" | "1") => Input::SetMute(rl::SetMuteRequest {
                operation_id,
                conversation_id: room,
                muted: Some(text == "1"),
            }),
            Method::SendMessage => text_input(room, op, text)?,
            _ => return Err(Status::Invalid),
        };
        let out = self.call(input)?;
        self.validate_chat(&out, room, options.read_ids, false)?;
        if let Output::DecideJoin(reply) = &out {
            let (key, accept) = options.decision.ok_or(Status::Protocol)?;
            check(reply.application.as_ref().is_some_and(|a| {
                a.application_id == key
                    && a.state()
                        == if accept {
                            rl::JoinState::Accepted
                        } else {
                            rl::JoinState::Rejected
                        }
            }))?;
        }
        Ok(out)
    }
}
