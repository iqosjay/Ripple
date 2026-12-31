use crate::storage::Settings;
use ripple_client_core::{
    conversation,
    rl::{self, message_body::Content},
};
#[cfg(test)]
use rl_runtime::Wire;
use std::{path::PathBuf, sync::Arc};
use zeroize::Zeroizing;

rl_runtime::record! {
    #[derive(Default, Debug, Clone)]
    pub struct Snapshot {
        pub me: Option<rl::User>,
        pub contacts: Vec<rl::Contact>,
        pub groups: Vec<rl::Group>,
        pub conversations: Vec<rl::Conversation>,
        pub dialogs: Vec<rl::DialogState>,
        pub cursor: i64,
        pub unsynced: std::collections::BTreeMap<i32, String>,
        pub group_tips: Vec<rl::ChatMessage>,
    }
}
pub type Room = i32;
pub const BOT: i32 = 1;
pub const PIN: i32 = 1;
pub const MUTE: i32 = 2;
pub const ARCHIVE: i32 = 4;
pub const HIDE: i32 = 16;

// Only an opaque identity and display state cross onto the UI thread for an active call.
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
pub fn message_id(msg: &rl::ChatMessage) -> i64 {
    msg.key.map_or(0, |k| k.message_id)
}
pub fn file_of(msg: &rl::ChatMessage) -> Option<&rl::FileInfo> {
    match msg.body.as_ref()?.content.as_ref()? {
        Content::Image(i) => i.image.as_ref(),
        Content::Audio(a) => a.file.as_ref(),
        Content::File(f) => Some(f),
        _ => None,
    }
}
fn call_summary(call: &rl::CallRecord) -> String {
    let kind = if call.kind() == rl::CallKind::Video {
        "视频通话"
    } else {
        "语音通话"
    };
    let detail = match call.result() {
        rl::CallState::Ended => {
            let seconds = call.duration_ms / 1000;
            if seconds >= 3600 {
                format!(
                    "{}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                )
            } else {
                format!("{:02}:{:02}", seconds / 60, seconds % 60)
            }
        }
        rl::CallState::Rejected => "已拒绝".into(),
        rl::CallState::Cancelled => "已取消".into(),
        rl::CallState::Missed => "无人接听".into(),
        _ => "已结束".into(),
    };
    format!("{kind} · {detail}")
}

pub fn summary(msg: &rl::ChatMessage) -> String {
    match msg.body.as_ref().and_then(|b| b.content.as_ref()) {
        Some(Content::Text(t)) => t.text.clone(),
        Some(Content::Call(call)) => call_summary(call),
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
pub fn bubble_label(msg: &rl::ChatMessage) -> String {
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
    pub fn set_profile(&mut self, user: rl::User) {
        if self
            .me
            .as_ref()
            .is_some_and(|old| old.user_id == user.user_id && old.revision <= user.revision)
        {
            self.me = Some(user);
        }
    }
    pub fn replace_contacts(&mut self, mut contacts: Vec<rl::Contact>) {
        let previous: std::collections::HashMap<_, _> = self
            .contacts
            .iter()
            .filter_map(|entry| entry.peer.as_ref())
            .map(|user| (user.user_id, user))
            .collect();
        for user in contacts.iter_mut().filter_map(|entry| entry.peer.as_mut()) {
            if let Some(&newer) = previous
                .get(&user.user_id)
                .filter(|old| old.revision > user.revision)
            {
                user.clone_from(newer);
            }
        }
        self.contacts = contacts;
    }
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
    pub fn contact(&self, r: Room) -> Option<&rl::Contact> {
        self.contacts
            .iter()
            .find(|v| v.peer.as_ref().is_some_and(|u| u.user_id == r))
    }
    pub fn friend(&self, r: Room) -> Option<&rl::Contact> {
        if r <= BOT || r == self.uid() {
            return None;
        }
        self.contact(r)
            .filter(|contact| contact.state() == rl::ContactState::Accepted)
    }
    pub fn remark(&self, r: Room) -> &str {
        self.friend(r).map_or("", |contact| contact.remark.trim())
    }
    pub fn user(&self, r: Room) -> Option<&rl::User> {
        if r == self.uid() {
            self.me.as_ref()
        } else {
            self.contact(r)?.peer.as_ref()
        }
    }
    pub fn group(&self, r: Room) -> Option<&rl::Group> {
        self.groups.iter().find(|v| v.group_id == -r)
    }
    pub fn avatar_version(&self, r: Room) -> Option<&[u8]> {
        let version = if r < 0 {
            &self.group(r)?.avatar_file_id
        } else {
            &self.user(r)?.avatar_file_id
        };
        (!version.is_empty()).then_some(version.as_slice())
    }
    pub fn visible_avatars(&self) -> impl Iterator<Item = (Room, &[u8])> {
        self.me
            .iter()
            .chain(self.contacts.iter().filter_map(|c| c.peer.as_ref()))
            .map(|u| (u.user_id, u.avatar_file_id.as_slice()))
            .chain(
                self.groups
                    .iter()
                    .map(|g| (-g.group_id, g.avatar_file_id.as_slice())),
            )
            .filter(|(_, version)| !version.is_empty())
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
    pub fn dialog(&self, r: Room) -> rl::DialogState {
        let id = self.id(r);
        self.dialogs
            .iter()
            .find(|d| d.conversation_id == id)
            .cloned()
            .unwrap_or(rl::DialogState {
                conversation_id: id,
                hidden_through: -1,
                ..Default::default()
            })
    }
    pub fn merge(&mut self, rows: Vec<rl::DialogState>) {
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
    pub fn last(&self, r: Room) -> Option<&rl::ChatMessage> {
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
            self.group(r).map_or(0, |g| u64::from(g.unread_count))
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
pub struct ProfileEdit {
    pub owner: i32,
    pub nickname: Option<String>,
    pub photo: Option<PathBuf>,
    pub bio: Option<String>,
    pub gender: Option<String>,
}

impl ProfileEdit {
    pub fn text(
        current: &rl::User,
        nickname: String,
        bio: String,
        gender: String,
    ) -> Result<Option<Self>, &'static str> {
        if current.revision <= 0 {
            return Err("正在读取个人资料，请稍后再保存。");
        }
        let name = nickname.trim();
        if name.is_empty()
            || nickname.chars().count() > 32
            || !ripple_client_core::valid_bio(&nickname)
        {
            return Err("昵称需要 1 到 32 个字符，不能包含换行或控制字符。");
        }
        if !ripple_client_core::valid_bio(&bio) {
            return Err("个签最多 140 个字符，不能包含换行或控制字符。");
        }
        if !ripple_client_core::valid_gender(&gender) {
            return Err("性别最多 32 个字符，不能包含换行或控制字符。");
        }
        let edit = Self {
            owner: current.user_id,
            nickname: (name != current.nickname).then_some(nickname),
            photo: None,
            bio: (bio != current.bio).then_some(bio),
            gender: (gender != current.gender).then_some(gender),
        };
        Ok(
            (edit.nickname.is_some() || edit.bio.is_some() || edit.gender.is_some())
                .then_some(edit),
        )
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verification {
    Register,
    Reset,
}

#[derive(Clone)]
pub struct EmailChallenge {
    pub purpose: Verification,
    pub email: String,
    pub id: Vec<u8>,
    pub operation: Vec<u8>,
    pub resend_at: std::time::Instant,
}

// Only opaque event references are persisted. Device details and verification
// codes are always obtained from the active authenticated connection.
rl_runtime::record! {
    #[derive(Clone, Default)]
    pub struct CenterPreferences {
        pub viewed: Vec<String>,
        pub dismissed: bool,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Application {
    Friend(i64),
    Group(Room, i64),
}

#[derive(Clone)]
pub enum UserAction {
    CenterPreferences(i32, CenterPreferences),
    HistoryRequest(i32),
    HistoryReview(Box<ripple_client_core::HistoryTicket>, bool),
    Typing(Room, bool, std::time::Instant),
    Call(CallAction),
    Remark(Room, String),
    Code(Verification, String),
    Auth(
        String,
        Zeroizing<String>,
        Option<(EmailChallenge, Zeroizing<String>)>,
    ),
    Logout,
    Find(String),
    Contact(i32, i64, bool),
    Profile(ProfileEdit),
    Create(String, String),
    Join(i32),
    GroupEdit(Room, String, Option<PathBuf>, Option<rl::JoinPolicy>),
    Applications(Room),
    DecideGroup(Room, i64, bool),
    Leave(Room, bool),
    Open(Room),
    Older(Room, Vec<u8>),
    Read(Room, Vec<i64>),
    Send(SendItem),
    DismissDelivery(Vec<u8>),
    Download(rl::MessageKey, rl::FileInfo, Option<PathBuf>, usize),
    Thumbnail(usize, Room, rl::MessageKey, rl::FileInfo),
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
    CenterPreferences(CenterPreferences),
    Security(ripple_client_core::SecurityCenter, Option<String>),
    SecurityUnavailable,
    HistoryRequested,
    HistoryRestored,
    HistoryReady,
    Missing(Room, Vec<(i64, bool)>),
    MissingSummary(bool),
    GroupRequests(Room, Vec<rl::JoinApplication>),
    Reviewed(Application, bool),
    ReviewReady,
    ChatAction(Room, rl::ChatAction, std::time::Instant),
    Call(Option<CallInfo>),
    RemarkSaved(Room, String),
    Settings(Settings),
    Login,
    Online(bool),
    Code(EmailChallenge),
    PasswordReset(String),
    Home(Box<Snapshot>),
    ProfileSaved(ProfileEdit),
    ProfilesInvalidated,
    ProfilesChanged(std::collections::BTreeMap<i32, i64>),
    Found(String, rl::User),
    Open(Room),
    History(Room, rl::GetHistoryResponse, bool),
    Members(Room, Vec<rl::GroupMember>),
    Applications(Room, Vec<rl::JoinApplication>),
    Avatar(i32, Vec<u8>, Photo),
    AvatarUnavailable(Room, Vec<u8>),
    Preview(usize, crate::media::Preview),
    PreviewFailed(usize),
    Thumbnail(usize, Option<Photo>),
    Poster(usize, crate::media::Clip),
    Voice(usize, Playback),
    DecoderFailed(usize),
    Notice(Room, String, String),
    Sent(Vec<u8>, bool),
    Delivery(Room, Box<ripple_client_core::DeliveryRecord>),
    Removed(Room, Vec<i64>),
    Info(&'static str),
    Ready,
    Failure(&'static str),
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_edits_keep_missing_empty_and_raw_text_distinct() {
        let current = rl::User {
            user_id: 10000,
            revision: 4,
            nickname: "Kai".into(),
            gender: "自由填写".into(),
            ..Default::default()
        };
        let edit = |name: &str, gender: &str| {
            ProfileEdit::text(&current, name.into(), String::new(), gender.into())
        };
        assert!(edit("Kai", "自由填写").unwrap().is_none());
        let change = edit("Lee", "自由填写").unwrap().unwrap();
        assert_eq!(change.nickname.as_deref(), Some("Lee"));
        assert_eq!(change.gender, None);
        assert_eq!(change.bio, None);
        for gender in ["", "   ", "  自定义  ", &"🌊".repeat(32)] {
            let change = edit("Kai", gender).unwrap().unwrap();
            assert_eq!(change.gender.as_deref(), Some(gender));
            assert_eq!(change.nickname, None);
        }
        for gender in ["a\nb", "\u{2066}", &"🌊".repeat(33)] {
            assert!(edit("Kai", gender).is_err());
        }
        for name in ["", "   ", "a\tb", &"a".repeat(33)] {
            assert!(edit(name, "").is_err());
        }
    }

    #[test]
    fn revoked_cards_disappear_and_older_replies_do_not_replace_profiles() {
        let user = |user_id, revision| rl::User {
            user_id,
            revision,
            ..Default::default()
        };
        let contact = |rev| rl::Contact {
            peer: Some(user(10001, rev)),
            ..Default::default()
        };
        let mut home = Snapshot {
            me: Some(user(10000, 5)),
            contacts: vec![contact(5)],
            ..Default::default()
        };
        home.set_profile(user(10000, 4));
        home.set_profile(user(10002, 9));
        assert_eq!(home.me, Some(user(10000, 5)));
        home.replace_contacts(vec![contact(4)]);
        assert_eq!(home.user(10001), Some(&user(10001, 5)));
        home.replace_contacts(vec![]);
        assert_eq!(home.user(10001), None);
    }
    #[test]
    fn call_records_use_connected_duration_and_never_open_as_media() {
        use rl::{CallKind as Kind, CallState as State};
        for (kind, result, duration_ms, expected) in [
            (Kind::Voice, State::Ended, 65_100, "语音通话 · 01:05"),
            (Kind::Video, State::Ended, 3_661_900, "视频通话 · 1:01:01"),
            (Kind::Voice, State::Missed, 0, "语音通话 · 无人接听"),
            (Kind::Voice, State::Cancelled, 0, "语音通话 · 已取消"),
            (Kind::Video, State::Rejected, 0, "视频通话 · 已拒绝"),
        ] {
            let message = rl::ChatMessage {
                body: Some(rl::MessageBody {
                    content: Some(Content::Call(rl::CallRecord {
                        kind: kind as i32,
                        result: result as i32,
                        duration_ms,
                        ..Default::default()
                    })),
                }),
                ..Default::default()
            };
            assert_eq!(summary(&message), expected);
            assert_eq!(bubble_label(&message), expected);
            assert!(file_of(&message).is_none());
        }
    }

    #[test]
    fn voice_labels_only_show_seconds() {
        for (ms, expected) in [(80, "1″"), (2300, "3″"), (61000, "61″")] {
            let message = rl::ChatMessage {
                body: Some(rl::MessageBody {
                    content: Some(Content::Audio(rl::AudioContent {
                        file: Some(rl::FileInfo {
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
            me: Some(rl::User {
                user_id: 10100,
                ..Default::default()
            }),
            contacts: vec![rl::Contact {
                state: 2,
                peer: Some(rl::User {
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
        home.contacts.push(rl::Contact {
            state: rl::ContactState::Accepted as i32,
            peer: Some(rl::User {
                user_id: 10002,
                nickname: "Alice".into(),
                ..Default::default()
            }),
            remark: "姐姐 🌻".into(),
            ..Default::default()
        });
        let mut cached = Snapshot::decode(home.encode_to_vec().unwrap().as_slice()).unwrap();
        assert_eq!(cached.name(10002), "姐姐 🌻");
        assert_eq!(cached.rooms(true, false, "姐姐"), [10002]);
        assert_eq!(cached.rooms(true, false, "ALICE"), [10002]);
        assert_eq!(cached.name(BOT), "Ripple Bot");
        assert!(cached.friend(BOT).is_none());
        cached.contacts[1].state = rl::ContactState::Pending as i32;
        assert!(cached.friend(10002).is_none());
        assert_eq!(cached.name(10002), "Alice");
        cached.contacts[1].state = rl::ContactState::Accepted as i32;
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
