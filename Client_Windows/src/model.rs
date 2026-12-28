use crate::storage::Settings;
use prost::Message;
use ripple_client_core::{
    conversation,
    pb::{self, message_body::Content},
};
use std::{path::PathBuf, sync::Arc};
use zeroize::Zeroizing;

#[derive(Message, Clone)]
pub struct Snapshot {
    #[prost(message, optional, tag = "1")]
    pub me: Option<pb::User>,
    #[prost(message, repeated, tag = "2")]
    pub contacts: Vec<pb::Contact>,
    #[prost(message, repeated, tag = "3")]
    pub groups: Vec<pb::Group>,
    #[prost(message, repeated, tag = "4")]
    pub conversations: Vec<pb::Conversation>,
    #[prost(message, repeated, tag = "5")]
    pub dialogs: Vec<pb::DialogState>,
    #[prost(int64, tag = "6")]
    pub cursor: i64,
    #[prost(map = "int32,string", tag = "7")]
    pub unsynced: std::collections::HashMap<i32, String>,
    #[prost(message, repeated, tag = "8")]
    pub group_tips: Vec<pb::ChatMessage>,
}
pub type Room = i32;
pub const BOT: i32 = 1;
pub const PIN: i32 = 1;
pub const MUTE: i32 = 2;
pub const ARCHIVE: i32 = 4;
pub const HIDE: i32 = 16;

// Only an opaque identity and display state cross onto the UI thread. Calls are never cached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CallInfo {
    pub id: [u8; 16],
    pub peer: Room,
    pub video: bool,
    pub outgoing: bool,
    pub accepted: bool,
}

#[derive(Clone, Copy)]
pub enum CallAction {
    Dial(Room, bool),
    Answer([u8; 16]),
    HangUp([u8; 16]),
}

pub fn peer(uid: i32, conversation: i64) -> Room {
    let hi = (conversation >> 32) as i32;
    let lo = conversation as i32;
    if hi == 0 {
        lo.saturating_neg()
    } else if hi == uid {
        lo
    } else {
        hi
    }
}
pub fn message_id(msg: &pb::ChatMessage) -> i64 {
    msg.key.map_or(0, |k| k.message_id)
}
pub fn file_of(msg: &pb::ChatMessage) -> Option<&pb::FileInfo> {
    match msg.body.as_ref()?.content.as_ref()? {
        Content::Image(i) => i.image.as_ref(),
        Content::Audio(a) => a.file.as_ref(),
        Content::File(f) => Some(f),
        _ => None,
    }
}
pub fn summary(msg: &pb::ChatMessage) -> String {
    match msg.body.as_ref().and_then(|b| b.content.as_ref()) {
        Some(Content::Text(t)) => t.text.clone(),
        Some(Content::Image(_)) => "图片".into(),
        Some(Content::Audio(a)) => format!("{}″", a.duration_ms.div_ceil(1000)),
        Some(Content::File(x)) if x.mime_type == "video/mp4" => "视频".into(),
        Some(Content::File(_)) => "文件".into(),
        Some(Content::System(s)) => match s.action {
            1 => "群聊已创建",
            2 => "成员加入群聊",
            3 => "成员离开群聊",
            4 => "群聊已解散",
            _ => "群聊动态",
        }
        .into(),
        _ => "消息".into(),
    }
}
pub fn bubble_label(msg: &pb::ChatMessage) -> String {
    let label = summary(msg);
    match msg.body.as_ref().and_then(|b| b.content.as_ref()) {
        Some(Content::Audio(_)) => label,
        _ => match file_of(msg) {
            Some(f) => format!("{label}    {:.1} KiB", f.size_bytes as f64 / 1024.),
            None => label,
        },
    }
}

pub fn stamp(ms: i64) -> String {
    let Ok(time) = time::OffsetDateTime::from_unix_timestamp(ms / 1000) else {
        return String::new();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let d = time.to_offset(offset);
    if d.date() == time::OffsetDateTime::now_utc().to_offset(offset).date() {
        format!("{:02}:{:02}", d.hour(), d.minute())
    } else {
        format!("{}/{}", d.month() as u8, d.day())
    }
}

impl Snapshot {
    pub fn uid(&self) -> i32 {
        self.me.as_ref().map_or(0, |m| m.user_id)
    }
    pub fn id(&self, r: Room) -> i64 {
        if r < 0 {
            -(r as i64)
        } else {
            conversation(self.uid(), r)
        }
    }
    pub fn contact(&self, r: Room) -> Option<&pb::Contact> {
        self.contacts
            .iter()
            .find(|v| v.peer.as_ref().is_some_and(|u| u.user_id == r))
    }
    pub fn friend(&self, r: Room) -> Option<&pb::Contact> {
        if r <= BOT || r == self.uid() {
            return None;
        }
        self.contact(r)
            .filter(|contact| contact.state() == pb::ContactState::Accepted)
    }
    pub fn remark(&self, r: Room) -> &str {
        self.friend(r).map_or("", |contact| contact.remark.trim())
    }
    pub fn user(&self, r: Room) -> Option<&pb::User> {
        if r == self.uid() {
            self.me.as_ref()
        } else {
            self.contact(r)?.peer.as_ref()
        }
    }
    pub fn group(&self, r: Room) -> Option<&pb::Group> {
        self.groups.iter().find(|v| v.group_id == -r)
    }
    pub fn name(&self, r: Room) -> String {
        let remark = self.remark(r);
        if !remark.is_empty() {
            return remark.to_owned();
        }
        if let Some(g) = self.group(r) {
            g.name.clone()
        } else {
            self.user(r)
                .filter(|u| !u.nickname.is_empty())
                .map(|u| u.nickname.clone())
                .unwrap_or_else(|| format!("ID {}", r.abs()))
        }
    }
    pub fn dialog(&self, r: Room) -> pb::DialogState {
        let id = self.id(r);
        self.dialogs
            .iter()
            .find(|d| d.conversation_id == id)
            .cloned()
            .unwrap_or(pb::DialogState {
                conversation_id: id,
                hidden_through: -1,
                ..Default::default()
            })
    }
    pub fn merge(&mut self, rows: Vec<pb::DialogState>) {
        for row in rows {
            if let Some(d) = self
                .dialogs
                .iter_mut()
                .find(|d| d.conversation_id == row.conversation_id)
            {
                if row.revision >= d.revision {
                    *d = row
                }
            } else {
                self.dialogs.push(row)
            }
        }
    }
    pub fn draft(&self, r: Room) -> String {
        self.unsynced
            .get(&r)
            .cloned()
            .unwrap_or_else(|| self.dialog(r).draft)
    }
    pub fn last(&self, r: Room) -> Option<&pb::ChatMessage> {
        if r < 0 {
            self.group_tips
                .iter()
                .find(|msg| msg.key.is_some_and(|k| k.conversation_id == self.id(r)))
        } else {
            self.conversations
                .iter()
                .find(|c| c.conversation_id == self.id(r))?
                .last_message
                .as_ref()
        }
    }
    pub fn unread(&self, r: Room) -> u64 {
        if r < 0 {
            self.group(r).map_or(0, |g| {
                u64::from(g.unread_count) + u64::from(g.pending_count)
            })
        } else {
            self.conversations
                .iter()
                .find(|c| c.conversation_id == self.id(r))
                .map_or(0, |c| c.unread_count)
        }
    }
    pub fn rooms(&self, contacts: bool, archive: bool, filter: &str) -> Vec<Room> {
        let mut rooms: Vec<_> = self
            .contacts
            .iter()
            .filter(|c| matches!(c.state, 1 | 2))
            .filter_map(|c| c.peer.as_ref().map(|u| u.user_id))
            .chain(self.groups.iter().map(|v| -v.group_id))
            .collect();
        let needle = filter.to_lowercase();
        rooms.retain(|&r| {
            let d = self.dialog(r);
            let msg = self.last(r);
            let pending = self.contact(r).is_some_and(|c| c.state == 1);
            let shown = contacts
                || (!pending
                    && d.archived == archive
                    && (r < 0 || msg.is_some() || !self.draft(r).is_empty() || d.pinned)
                    && (d.hidden_through < msg.map_or(0, message_id) || !self.draft(r).is_empty()));
            shown
                && (needle.is_empty()
                    || self.name(r).to_lowercase().contains(&needle)
                    || self
                        .user(r)
                        .is_some_and(|u| u.nickname.to_lowercase().contains(&needle))
                    || r.abs().to_string().contains(&needle)
                    || msg.is_some_and(|m| summary(m).to_lowercase().contains(&needle)))
        });
        if contacts {
            rooms.sort_by_key(|&r| {
                (
                    self.contact(r).map_or(3, |c| c.state),
                    r != BOT,
                    self.name(r),
                )
            })
        } else {
            rooms.sort_by_key(|&r| {
                std::cmp::Reverse((
                    self.dialog(r).pinned,
                    self.last(r).map_or(0, |m| m.created_at),
                ))
            })
        }
        rooms
    }
}
#[derive(Clone)]
pub enum Attachment {
    File(PathBuf),
    Bitmap(Arc<Vec<u8>>),
}
#[derive(Clone)]
pub struct SendItem {
    pub room: Room,
    pub op: Vec<u8>,
    pub text: String,
    pub media: Option<Attachment>,
}
#[derive(Clone)]
pub enum UserAction {
    Call(CallAction),
    Remark(Room, String),
    Code(String),
    Auth(String, Zeroizing<String>, Option<String>),
    Logout,
    Find(String),
    Contact(i32, i64, bool),
    Profile {
        nickname: Option<String>,
        photo: Option<PathBuf>,
        bio: Option<String>,
    },
    Create(String, String),
    Join(i32),
    GroupEdit(Room, String, Option<PathBuf>, Option<pb::JoinPolicy>),
    Applications(Room),
    DecideGroup(Room, i64, bool),
    Leave(Room, bool),
    Open(Room),
    Older(Room, Vec<u8>),
    Read(Room, Vec<i64>),
    Send(SendItem),
    Download(pb::MessageKey, pb::FileInfo, Option<PathBuf>, usize),
    Thumbnail(usize, Room, pb::MessageKey, pb::FileInfo),
    CancelThumbnail,
    RetainMedia(Room, std::collections::HashSet<i64>),
    PreviewDraft(Attachment, usize),
    Patch(Room, i32, bool, i64),
    Draft(Room, String),
    Delete(Room, i64, bool),
    Clear(Room, i64),
    Settings(Settings),
    Purge,
    Sync,
    Quit,
}
pub struct Photo {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
pub enum Playback {
    Position { fraction: f32, paused: bool },
    Ended,
    Failed,
}
pub enum Event {
    Call(Option<CallInfo>),
    RemarkSaved(Room, String),
    Settings(Settings),
    Login,
    Online(bool),
    Code(u32),
    Home(Box<Snapshot>),
    Found(String, pb::User),
    Open(Room),
    History(Room, pb::GetHistoryResponse, bool),
    Members(Room, Vec<pb::GroupMember>),
    Applications(Room, Vec<pb::JoinApplication>),
    Avatar(i32, Vec<u8>, Photo),
    Preview(usize, crate::media::Preview),
    PreviewFailed(usize),
    Thumbnail(usize, Option<Photo>),
    Poster(usize, crate::media::Clip),
    Voice(usize, Playback),
    DecoderFailed(usize),
    Notice(Room, String, String),
    Sent(Vec<u8>, bool),
    Info(&'static str),
    Ready,
    Failure(&'static str),
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voice_labels_only_show_seconds() {
        for (ms, expected) in [(80, "1″"), (2300, "3″"), (61000, "61″")] {
            let message = pb::ChatMessage {
                body: Some(pb::MessageBody {
                    content: Some(Content::Audio(pb::AudioContent {
                        file: Some(pb::FileInfo {
                            size_bytes: 61440,
                            mime_type: "audio/mp4".into(),
                            ..Default::default()
                        }),
                        duration_ms: ms,
                    })),
                }),
                ..Default::default()
            };
            assert_eq!(summary(&message), expected);
            assert_eq!(bubble_label(&message), expected);
        }
    }

    fn data() -> Snapshot {
        Snapshot {
            me: Some(pb::User {
                user_id: 10100,
                ..Default::default()
            }),
            contacts: vec![pb::Contact {
                state: 2,
                peer: Some(pb::User {
                    user_id: 1,
                    nickname: "Ripple Bot".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    #[test]
    fn private_remarks_survive_cache_and_search_keeps_the_real_name() {
        let mut home = data();
        home.contacts[0].remark = "ignore this robot alias".into();
        home.contacts.push(pb::Contact {
            state: pb::ContactState::Accepted as i32,
            peer: Some(pb::User {
                user_id: 10002,
                nickname: "Alice".into(),
                ..Default::default()
            }),
            remark: "姐姐 🌻".into(),
            ..Default::default()
        });
        let mut cached = Snapshot::decode(home.encode_to_vec().as_slice()).unwrap();
        assert_eq!(cached.name(10002), "姐姐 🌻");
        assert_eq!(cached.rooms(true, false, "姐姐"), [10002]);
        assert_eq!(cached.rooms(true, false, "ALICE"), [10002]);
        assert_eq!(cached.name(BOT), "Ripple Bot");
        assert!(cached.friend(BOT).is_none());
        cached.contacts[1].state = pb::ContactState::Pending as i32;
        assert!(cached.friend(10002).is_none());
        assert_eq!(cached.name(10002), "Alice");
        cached.contacts[1].state = pb::ContactState::Accepted as i32;
        cached.contacts[1].remark.clear();
        assert_eq!(cached.name(10002), "Alice");
    }

    #[test]
    fn identity() {
        let s = data();
        for r in [1, 10001, 20030, -10001] {
            assert_eq!(peer(s.uid(), s.id(r)), r)
        }
    }
    #[test]
    fn revision_and_draft() {
        let mut s = data();
        assert_eq!(s.rooms(true, false, "bot"), [1]);
        assert!(s.rooms(false, false, "").is_empty());
        let mut d = s.dialog(1);
        d.revision = 4;
        d.draft = "remote".into();
        s.merge(vec![d.clone()]);
        s.unsynced.insert(1, "local".into());
        d.draft = "older".into();
        d.revision = 2;
        s.merge(vec![d]);
        assert_eq!(s.rooms(false, false, ""), [1]);
        assert_eq!(s.draft(1), "local");
        s.unsynced.clear();
        assert_eq!(s.draft(1), "remote");
    }
}
