//! Text chat uses the same message RPCs for accepted contacts and joined groups.
use super::{
    home::{message, Home, Relation},
    *,
};
use crate::attachment;
use ripple_client_core::{valid_chat_message, valid_read_receipts, Download};
use rl::message_body::Content;

#[derive(Default)]
pub(super) struct Thread {
    pub peer: i32,
    pub rows: Vec<Line>,
    pub cursor: Vec<u8>,
}

pub(super) struct Line {
    pub id: i64,
    pub sender: i32,
    pub text: String,
    pub file: Option<rl::FileInfo>,
    pub time: i64,
    pub read: bool,
}

pub(super) struct Preview {
    pub time: i64,
    pub text: String,
}

impl Preview {
    fn from_message(m: &rl::ChatMessage, uid: i32, room: i32) -> io::Result<Self> {
        if !valid_chat_message(m, uid, conversation(uid, room), room > 0) {
            return Err(unexpected());
        }
        let text = match m.body.as_ref().and_then(|b| b.content.as_ref()) {
            Some(Content::Text(t)) => t.text.clone(),
            Some(Content::Call(record)) => crate::call_summary(record),
            Some(Content::Image(_)) => "[图片]".into(),
            Some(Content::Audio(_)) => "[音频]".into(),
            Some(Content::File(file)) if file.mime_type == "video/mp4" => "[视频]".into(),
            _ => return Err(unexpected()),
        };
        Ok(Self {
            time: m.created_at,
            text,
        })
    }
}

pub(super) use ripple_client_core::room_conversation as conversation;

impl Home {
    pub(super) fn can_chat(&self, room: i32) -> bool {
        if room < 0 {
            self.groups
                .iter()
                .any(|g| Some(g.group_id) == room.checked_neg() && !g.dissolved)
        } else {
            self.friend(room)
        }
    }

    pub fn friend(&self, id: i32) -> bool {
        self.contacts
            .iter()
            .any(|c| c.id == id && c.relation == Relation::Friend)
    }

    pub(super) fn replace_groups(&mut self, groups: Vec<rl::Group>) {
        let joined = |room: &i32| groups.iter().any(|g| -g.group_id == *room);
        self.previews.retain(|room, _| *room > 0 || joined(room));
        self.pending_previews.retain(joined);
        // ListGroups has no last message. Fetch one row per idle turn, never
        // a history for every group on every timer tick.
        for group in &groups {
            let room = -group.group_id;
            let changed = self
                .groups
                .iter()
                .find(|g| g.group_id == group.group_id)
                .is_none_or(|old| {
                    old.revision != group.revision || old.unread_count != group.unread_count
                });
            if changed && room != self.direct.peer && !self.pending_previews.contains(&room) {
                if group.unread_count > 0 {
                    self.pending_previews.push_front(room);
                } else {
                    self.pending_previews.push_back(room);
                }
            }
        }
        self.groups = groups;
    }

    pub fn has_pending_preview(&self) -> bool {
        !self.pending_previews.is_empty()
    }

    pub async fn next_preview<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        let Some(room) = self.pending_previews.pop_front() else {
            return Ok(());
        };
        if room == self.direct.peer || !self.can_chat(room) {
            return Ok(());
        }
        let request = Request::GetHistory(rl::GetHistoryRequest {
            conversation_id: conversation(self.uid, room),
            pagination: Some(rl::SnapshotPage {
                page: Some(rl::PageRequest {
                    limit: 1,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        });
        // A preview must not populate the active thread or report a read.
        match client.authorized(vault, request).await? {
            Response::GetHistory(page) if page.messages.len() <= 1 => {
                if let Some(last) = page.messages.last() {
                    self.previews
                        .insert(room, Preview::from_message(last, self.uid, room)?);
                } else {
                    self.previews.remove(&room);
                }
            }
            Response::Error(_) => {
                self.previews.remove(&room);
            }
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub async fn inbox<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        let response = client
            .authorized(vault, Request::ListConversations(Default::default()))
            .await?;
        match response {
            Response::ListConversations(list) => {
                self.unread.clear();
                self.previews.retain(|room, _| *room < 0);
                for entry in list.conversations {
                    let Some(rl::conversation::Peer::UserId(id)) = entry.peer else {
                        return Err(unexpected());
                    };
                    if id == self.uid
                        || (id < 10000 && id != 1)
                        || entry.conversation_id != conversation(self.uid, id)
                    {
                        return Err(unexpected());
                    }
                    if entry.unread_count > 0 {
                        self.unread.insert(id, entry.unread_count);
                    }
                    if let Some(last) = entry.last_message {
                        self.previews
                            .insert(id, Preview::from_message(&last, self.uid, id)?);
                    }
                }
            }
            Response::Error(e) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub async fn open<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        peer: i32,
    ) -> io::Result<()> {
        self.direct = Default::default();
        if !self.can_chat(peer) {
            self.notice = "仅可向好友或已加入的群聊发送消息".into();
            return Ok(());
        }
        self.direct.peer = peer;
        self.pull_drafts(client, vault).await?;
        self.history(client, vault, false).await
    }

    pub async fn history<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        earlier: bool,
    ) -> io::Result<()> {
        let peer = self.direct.peer;
        if !self.can_chat(peer) || (earlier && self.direct.cursor.is_empty()) {
            return Ok(());
        }
        let id = conversation(self.uid, peer);
        let cursor = if earlier {
            self.direct.cursor.clone()
        } else {
            vec![]
        };
        let request = Request::GetHistory(rl::GetHistoryRequest {
            seek: None,
            conversation_id: id,
            include_media: peer > 0,
            pagination: Some(rl::SnapshotPage {
                page: Some(rl::PageRequest {
                    limit: if peer > 0 { 64 } else { 40 },
                    cursor,
                }),
                ..Default::default()
            }),
        });
        match client.authorized(vault, request).await? {
            Response::GetHistory(history) => {
                let mut rows = Vec::new();
                for m in history.messages {
                    if !valid_chat_message(&m, self.uid, id, peer > 0) {
                        return Err(unexpected());
                    }
                    let key = m.key.ok_or_else(unexpected)?;
                    let (text, file) =
                        match m.body.and_then(|b| b.content).ok_or_else(unexpected)? {
                            Content::Text(t) => (
                                t.text.split('\n').map(clean).collect::<Vec<_>>().join("\n"),
                                None,
                            ),
                            _ if peer < 0 => return Err(unexpected()),
                            Content::Call(record) => {
                                let icon = if record.kind() == rl::CallKind::Video {
                                    "📹"
                                } else {
                                    "📞"
                                };
                                (format!("{icon} {}", crate::call_summary(&record)), None)
                            }
                            media => {
                                let (file, _) = attachment::describe(media)?;
                                let label = match file.mime_type.as_str() {
                                    "image/jpeg" => "图片",
                                    "video/mp4" => "视频",
                                    _ => "音频",
                                };
                                (
                                    format!(
                                        "[{label}]  {1:.1} KiB  ·  #{0}",
                                        key.message_id,
                                        file.size_bytes as f64 / 1024.0
                                    ),
                                    Some(file),
                                )
                            }
                        };
                    if key.message_id <= rows.last().map_or(0, |line: &Line| line.id) {
                        return Err(unexpected());
                    }
                    let read = if m.sender_id != self.uid {
                        m.my_receipt.is_some_and(|r| r.read_at.is_some())
                    } else {
                        m.author_summary.is_some_and(|s| s.read > 0)
                    };
                    rows.push(Line {
                        id: key.message_id,
                        sender: m.sender_id,
                        time: m.created_at,
                        text,
                        file,
                        read,
                    });
                }
                self.direct.cursor = history.page.unwrap_or_default().next_cursor;
                if earlier {
                    rows.append(&mut self.direct.rows);
                }
                self.direct.rows = rows;
                if !earlier {
                    self.pending_previews.retain(|room| *room != peer);
                    if let Some(last) = self.direct.rows.last() {
                        self.previews.insert(
                            peer,
                            Preview {
                                time: last.time,
                                text: last.text.clone(),
                            },
                        );
                    } else {
                        self.previews.remove(&peer);
                    }
                }
            }
            Response::Error(e) => {
                self.notice = message(&e);
                self.direct = Default::default();
            }
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub async fn send<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        text: &str,
    ) -> io::Result<()> {
        let peer = self.direct.peer;
        if !self.can_chat(peer) {
            self.notice = "请先选择好友或群聊".into();
            return Ok(());
        }
        let text = text.replace("\r\n", "\n");
        if !ripple_client_core::message_text::valid(
            &text,
            ripple_client_core::message_text::MAX_TEXT_BYTES,
        ) {
            self.notice = "请输入有效消息，最多 4096 个 UTF-8 字节".into();
            return Ok(());
        }
        self.send_content(
            client,
            vault,
            Content::Text(rl::TextContent {
                text,
                mentions: vec![],
            }),
        )
        .await
    }

    pub async fn attach<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        path: &str,
    ) -> io::Result<()> {
        if !self.friend(self.direct.peer) {
            self.notice = "请先选择一位好友".into();
            return Ok(());
        }
        let item = match attachment::load(path).await? {
            Ok(item) => item,
            Err(reason) => {
                self.notice = reason.to_owned();
                return Ok(());
            }
        };
        let peer_id = self.direct.peer;
        if peer_id > 1 {
            let query = Request::GetDeviceKeys(rl::GetDeviceKeysRequest { peer_id });
            match client.authorized(vault, query).await? {
                Response::GetDeviceKeys(list) => {
                    if !list.devices.iter().any(|key| key.user_id == peer_id) {
                        self.notice = "对方暂无可接收加密消息的设备，请稍后重试".into();
                        return Ok(());
                    }
                }
                Response::Error(error) => {
                    self.notice = message(&error);
                    return Ok(());
                }
                _ => return Err(unexpected()),
            }
        }
        let upload = item.stage(conversation(self.uid, peer_id))?;
        match attachment::publish(&upload, async |payload| {
            client.authorized(vault, payload).await
        })
        .await?
        {
            Ok(file) => {
                let file = upload.finish(client.core, file).map_err(connection_error)?;
                self.send_content(client, vault, item.content(file)).await?;
            }
            Err(e) => self.notice = message(&e),
        }
        Ok(())
    }

    pub(super) fn attachment(&self, id: i64) -> Option<&rl::FileInfo> {
        self.direct
            .rows
            .iter()
            .find(|row| row.id == id)
            .and_then(|row| row.file.as_ref())
    }

    pub async fn download<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        id: i64,
        save: Option<String>,
    ) -> io::Result<()> {
        let Some(file) = self.attachment(id).cloned() else {
            self.notice = "当前消息没有可用的附件".into();
            return Ok(());
        };
        #[cfg(windows)]
        if save.is_none() {
            let info = file.clone();
            if !client.dialog(move || crate::viewer::confirm(&info)).await? {
                return Ok(());
            }
        }
        let source = rl::download_chunk_request::Source::Message(rl::MessageKey {
            conversation_id: conversation(self.uid, self.direct.peer),
            message_id: id,
        });
        let mut transfer = Download::new(
            source,
            &file.file_id,
            &file.sha256,
            file.size_bytes as usize,
        )
        .map_err(connection_error)?;
        let bytes = loop {
            let request = transfer.request().map_err(connection_error)?;
            let reply = client.authorized(vault, request).await?;
            if let Response::Error(error) = reply {
                self.notice = format!("无法下载附件 · {}", error.code().as_str_name());
                return Ok(());
            }
            match transfer.receive(client.core, reply) {
                Ok(Some(bytes)) => break bytes,
                Ok(None) => continue,
                Err(Status::PermissionDenied) => {
                    self.notice = "此设备无法解密该附件".into();
                    return Ok(());
                }
                Err(_) => {
                    self.notice = "附件完整性校验失败".into();
                    return Ok(());
                }
            }
        };
        self.notice = if let Some(path) = save {
            match tokio::task::spawn_blocking(move || {
                attachment::write_new(std::path::Path::new(path.trim().trim_matches('"')), &bytes)
            })
            .await?
            {
                Ok(()) => "附件已保存".into(),
                Err(e) => format!("无法保存附件 · {e}"),
            }
        } else {
            crate::viewer::show(file.mime_type, bytes).await
        };
        Ok(())
    }

    async fn send_content<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        content: Content,
    ) -> io::Result<()> {
        let room = self.direct.peer;
        let id = conversation(self.uid, room);
        let sends_draft = matches!(&content, Content::Text(t) if t.text == self.drafts.text(room).replace("\r\n", "\n"));
        let request = Request::SendMessage(rl::SendMessageRequest {
            conversation_id: id,
            client_message_id: operation(),
            body: Some(rl::MessageBody {
                content: Some(content),
            }),
        });
        match client.authorized(vault, request).await? {
            Response::SendMessage(sent)
                if sent
                    .key
                    .is_some_and(|k| k.conversation_id == id && k.message_id > 0) =>
            {
                if sends_draft {
                    self.edit_draft(room, "");
                    self.save_draft(client, vault, room).await?;
                }
                self.history(client, vault, false).await?;
            }
            Response::Error(e) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    pub async fn read_visible<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        ids: Vec<i64>,
    ) -> io::Result<()> {
        if ids.is_empty() || self.direct.peer == 0 {
            return Ok(());
        }
        let id = conversation(self.uid, self.direct.peer);
        let request = Request::ReportRead(rl::ReportReadRequest {
            conversation_id: id,
            message_ids: ids.clone(),
        });
        match client.authorized(vault, request).await? {
            Response::ReportRead(reply)
                if valid_read_receipts(&reply.receipts, self.uid, id, &ids) =>
            {
                let mut newly_read = 0_u32;
                for line in &mut self.direct.rows {
                    if !line.read && line.sender != self.uid && ids.contains(&line.id) {
                        line.read = true;
                        newly_read += 1;
                    }
                }
                let peer = self.direct.peer;
                if let Some(group) = self.groups.iter_mut().find(|g| -g.group_id == peer) {
                    group.unread_count = group.unread_count.saturating_sub(newly_read);
                } else if let Some(count) = self.unread.get_mut(&peer) {
                    *count = count.saturating_sub(u64::from(newly_read));
                }
            }
            Response::Error(e) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        Ok(())
    }
}
