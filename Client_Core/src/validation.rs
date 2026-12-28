use super::*;
use crate::chat::{check, nickname, sent};
use pb::{conversation::Peer, message_body::Content};
use std::collections::HashSet;

fn group(g: &pb::Group) -> bool {
    g.group_id > 0
        && g.owner_id > 0
        && g.revision > 0
        && !g.dissolved
        && matches!(
            g.join_policy(),
            pb::JoinPolicy::Open | pb::JoinPolicy::Approval
        )
        && g.pending_count <= 128
        && g.unread_count <= i32::MAX as u32
        && nickname(&g.name)
        && crate::chat::valid_description(&g.description)
        && (g.avatar_file_id.is_empty() || valid_uuid(&g.avatar_file_id))
}

fn message(m: &pb::ChatMessage, viewer: i32, id: i64, private: bool) -> bool {
    let Some(k) = m.key else { return false };
    if k.conversation_id != id
        || k.message_id <= 0
        || m.created_at <= 0
        || !valid_uuid(&m.client_message_id)
        || m.sender_id <= 0
    {
        return false;
    }
    let Some(body) = m.body.as_ref().and_then(|v| v.content.as_ref()) else {
        return false;
    };
    match body {
        Content::Text(t)
            if ripple_wire::message_text::valid(&t.text, 4096) && t.mentions.is_empty() => {}
        other if crate::media::valid_content(other) => {}
        _ => return false,
    }
    if m.sender_id == viewer {
        m.my_receipt.is_none()
            && m.author_summary.is_some_and(|s| {
                (if private {
                    s.recipients == 1
                } else {
                    s.recipients < 128
                }) && s.delivered <= s.recipients
                    && s.read <= s.delivered
            })
    } else {
        (!private || conversation(viewer, m.sender_id) == id)
            && m.author_summary.is_none()
            && m.my_receipt
                .is_some_and(|r| r.user_id == viewer && r.key == Some(k))
    }
}

impl Client {
    pub(super) fn validate_chat(
        &self,
        out: &Output,
        id: i64,
        ids: &[i64],
        private: bool,
    ) -> Result<()> {
        let mut seen = HashSet::new();
        let mut expected: HashSet<i64> = ids.iter().copied().collect();
        check(match out {
            Output::ListConversations(v) => {
                v.conversations.len() <= 129
                    && !v.page.as_ref().is_some_and(|p| p.has_more)
                    && v.conversations.iter().all(|r| {
                        let Some(Peer::UserId(peer)) = r.peer else {
                            return false;
                        };
                        let room = conversation(self.user_id(), peer);
                        room > 0
                            && room == r.conversation_id
                            && seen.insert(peer)
                            && r.revision > 0
                            && r.unread_count <= i32::MAX as u64
                            && r.r#type() == pb::ConversationType::Private
                            && r.last_message.as_ref().is_some_and(|m| {
                                message(m, self.user_id(), room, true)
                                    && m.key
                                        .is_some_and(|k| k.message_id == r.last_visible_message_id)
                            })
                    })
            }
            Output::GetHistory(v) => {
                let mut last = 0;
                let count = if private { 64 } else { 40 };
                v.messages.len() <= count
                    && v.page.as_ref().is_none_or(|p| {
                        if p.has_more {
                            !v.messages.is_empty()
                                && p.next_cursor.len() == if private { 20 } else { 16 }
                        } else {
                            p.next_cursor.is_empty()
                        }
                    })
                    && v.messages.iter().all(|m| {
                        let current = m.key.map_or(0, |k| k.message_id);
                        current > std::mem::replace(&mut last, current)
                            && message(m, self.user_id(), id, private)
                    })
            }
            Output::ListGroups(v) => {
                v.groups.len() <= 64
                    && !v.page.as_ref().is_some_and(|p| p.has_more)
                    && v.groups.iter().all(|g| group(g) && seen.insert(g.group_id))
                    && v.muted_group_ids.iter().all(|k| seen.remove(k))
            }
            Output::GetGroup(v) => v.group.as_ref().is_some_and(|g| {
                group(g)
                    && i64::from(g.group_id) == id
                    && v.avatar_jpeg.len() <= 256 * 1024
                    && v.avatar_jpeg.is_empty() == g.avatar_file_id.is_empty()
            }),
            Output::ListMembers(v) => {
                v.members.len() <= 128
                    && !v.page.as_ref().is_some_and(|p| p.has_more)
                    && v.members.iter().all(|x| {
                        x.user.as_ref().is_some_and(|u| {
                            u.user_id > 0 && crate::media::valid_card(u) && seen.insert(u.user_id)
                        })
                    })
                    && seen.contains(&self.user_id())
            }
            Output::CreateGroup(v) => v
                .group
                .as_ref()
                .is_some_and(|g| group(g) && g.owner_id == self.user_id()),
            Output::UpdateGroup(v) => v.group.as_ref().is_some_and(|g| {
                group(g) && i64::from(g.group_id) == id && g.owner_id == self.user_id()
            }),
            Output::ListJoinApplications(v) => {
                v.applications.len() <= 128
                    && !v.page.as_ref().is_some_and(|p| p.has_more)
                    && v.applications.iter().all(|a| {
                        a.application_id > 0
                            && i64::from(a.group_id) == id
                            && a.state() == pb::JoinState::Pending
                            && a.applicant.as_ref().is_some_and(|u| {
                                u.user_id > 0 && nickname(&u.nickname) && seen.insert(u.user_id)
                            })
                    })
            }
            Output::DecideJoin(v) => v
                .application
                .as_ref()
                .is_some_and(|a| i64::from(a.group_id) == id),
            Output::JoinGroup(v) => v.application.as_ref().is_some_and(|a| {
                i64::from(a.group_id) == id
                    && matches!(a.state(), pb::JoinState::Accepted | pb::JoinState::Pending)
                    && a.applicant
                        .as_ref()
                        .is_some_and(|u| u.user_id == self.user_id())
            }),
            Output::SetMute(v) => v
                .conversation
                .as_ref()
                .is_some_and(|r| r.peer == Some(Peer::GroupId(id as i32))),
            Output::LeaveGroup(_) | Output::DissolveGroup(_) => !private,
            Output::SendMessage(v) => sent(v, id),
            Output::ReportRead(v) => {
                v.receipts.iter().all(|r| {
                    r.user_id == self.user_id()
                        && r.read_at.is_some()
                        && r.key.is_some_and(|k| {
                            k.conversation_id == id && expected.remove(&k.message_id)
                        })
                }) && expected.is_empty()
            }
            Output::ClearPrivateHistory(v) => {
                v.conversation_id == id && ids == [v.through_message_id]
            }
            Output::DeleteMessages(v) => {
                v.deleted_message_ids.iter().all(|k| expected.remove(k)) && expected.is_empty()
            }
            _ => false,
        })
    }
}
