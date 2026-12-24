//! Message IDs key history. Only the transport cursor counts receipts and tombstones.
use super::*;
use pb::sync_event::Update;

pub(super) struct Entry {
    pub sender: i32,
    pub time: i64,
    pub text: String,
    pub file: Option<pb::FileInfo>,
    pub read: bool,
}

pub(super) struct Chat {
    pub me: usize,
    pub profiles: [pb::User; 2],
    pub entries: BTreeMap<i64, Entry>,
    pub interactive: bool,
    pub events: bool,
    pub editable: bool,
    pub notice: String,
}

fn message_id(key: Option<pb::MessageKey>) -> io::Result<i64> {
    key.filter(|k| k.conversation_id == CHAT_ID && k.message_id > 0)
        .map(|k| k.message_id)
        .ok_or_else(unexpected)
}

impl Chat {
    pub fn new(me: usize, hello: pb::HelloResponse) -> Self {
        Self {
            me,
            profiles: USERS.map(|u| pb::User {
                user_id: u.id,
                nickname: u.name.into(),
                ..Default::default()
            }),
            entries: BTreeMap::new(),
            interactive: false,
            events: hello.supports_message_events,
            editable: hello.supports_profiles,
            notice: String::new(),
        }
    }

    pub fn set_profile(&mut self, user: pb::User) -> io::Result<()> {
        let index = USERS
            .iter()
            .position(|u| u.id == user.user_id)
            .ok_or_else(unexpected)?;
        if user.nickname.trim().is_empty()
            || user.nickname.chars().count() > 32
            || user.nickname.chars().any(|c| {
                c.is_control()
                    || matches!(c,
                '\u{061c}'|'\u{200e}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{206f}')
            })
        {
            return Err(unexpected());
        }
        if let Some(photo) = &user.avatar {
            if photo.file_id.len() != 16
                || photo.file_id != user.avatar_file_id
                || photo.mime_type != "image/jpeg"
                || !(1..=1_048_576).contains(&photo.size_bytes)
                || photo.sha256.len() != 32
            {
                return Err(unexpected());
            }
        }
        if user.revision >= self.profiles[index].revision {
            self.profiles[index] = user;
        }
        Ok(())
    }

    pub fn peer(&self) -> &pb::User {
        &self.profiles[1 - self.me]
    }
    pub fn own(&self, row: &Entry) -> bool {
        row.sender == USERS[self.me].id
    }
    pub fn unread(&self) -> usize {
        self.entries
            .values()
            .filter(|row| !self.own(row) && !row.read)
            .count()
    }

    pub fn inform(&mut self, message: impl Into<String>) {
        self.notice = message.into();
        if !self.interactive {
            println!("{}", self.notice);
        }
    }

    pub fn rejected(&mut self, error: pb::Error) -> io::Result<()> {
        self.inform(format!("操作未完成 · {}", error.code().as_str_name()));
        Ok(())
    }

    pub fn merge(&mut self, update: Update) -> io::Result<()> {
        match update {
            Update::Message(message) => {
                let id = message_id(message.key)?;
                let user = self
                    .profiles
                    .iter()
                    .find(|u| u.user_id == message.sender_id)
                    .ok_or_else(unexpected)?;
                let mine = message.sender_id == USERS[self.me].id;
                let read = if mine {
                    message.author_summary.is_some_and(|r| r.read > 0)
                } else {
                    message
                        .my_receipt
                        .as_ref()
                        .is_some_and(|r| r.read_at.is_some())
                };
                let (text, file) = match message
                    .body
                    .and_then(|b| b.content)
                    .ok_or_else(unexpected)?
                {
                    pb::message_body::Content::Text(content) => {
                        if !self.interactive {
                            println!("{}", render_text(&user.nickname, &content.text)?);
                            println!("#{id}{}", if mine && read { " · 已读" } else { "" });
                        }
                        (safe_text(&content.text)?, None)
                    }
                    content => {
                        let (file, label) = media::describe(content)?;
                        if !self.interactive {
                            println!("{}: [#{} {}]", user.nickname, id, label);
                        }
                        (format!("[{label}]"), Some(file))
                    }
                };
                self.entries.insert(
                    id,
                    Entry {
                        sender: message.sender_id,
                        time: message.created_at,
                        text,
                        file,
                        read,
                    },
                );
            }
            Update::Receipt(update) => {
                let receipt = update.receipt.ok_or_else(unexpected)?;
                let id = message_id(receipt.key)?;
                if let Some(entry) = self.entries.get_mut(&id) {
                    let mine = entry.sender == USERS[self.me].id;
                    if receipt.user_id != USERS[if mine { 1 - self.me } else { self.me }].id {
                        return Err(unexpected());
                    }
                    if receipt.read_at.is_some() && !entry.read {
                        entry.read = true;
                        if !self.interactive && mine {
                            println!("#{id} read");
                        }
                    }
                }
            }
            Update::Deleted(deleted)
                if deleted.conversation_id == CHAT_ID && !deleted.message_ids.is_empty() =>
            {
                for id in deleted.message_ids {
                    if id <= 0 {
                        return Err(unexpected());
                    }
                    if self.entries.remove(&id).is_some() && !self.interactive {
                        println!("#{id} deleted");
                    }
                }
            }
            Update::Suppressed(_) => {}
            _ => return Err(unexpected()),
        }
        Ok(())
    }
}
