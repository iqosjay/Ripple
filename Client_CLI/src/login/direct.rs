//! Text chat uses the same message RPCs for accepted contacts and joined groups.
use super::{
    home::{message, Home, Relation},
    *,
};
use crate::attachment;
use pb::message_body::Content;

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
    pub file: Option<pb::FileInfo>,
    pub time: i64,
    pub read: bool,
}

pub(super) fn conversation(uid: i32, room: i32) -> i64 {
    if room > 0 {
        (i64::from(uid.max(room)) << 32) | i64::from(uid.min(room))
    } else {
        -i64::from(room)
    }
}

impl Home {
    fn can_chat(&self, room: i32) -> bool {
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

    pub async fn inbox<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        let response = client
            .authorized(
                vault,
                Method::ListConversations,
                Request::ListConversations(Default::default()),
            )
            .await?;
        match response {
            Response::ListConversations(list) => {
                self.unread.clear();
                for entry in list.conversations {
                    let Some(pb::conversation::Peer::UserId(id)) = entry.peer else {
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
        let request = Request::GetHistory(pb::GetHistoryRequest {
            seek: None,
            conversation_id: id,
            include_media: peer > 0,
            pagination: Some(pb::SnapshotPage {
                page: Some(pb::PageRequest {
                    limit: if peer > 0 { 64 } else { 40 },
                    cursor,
                }),
                ..Default::default()
            }),
        });
        match client
            .authorized(vault, Method::GetHistory, request)
            .await?
        {
            Response::GetHistory(history) => {
                let mut rows = Vec::new();
                for m in history.messages {
                    let key = m.key.ok_or_else(unexpected)?;
                    let (text, file) =
                        match m.body.and_then(|b| b.content).ok_or_else(unexpected)? {
                            Content::Text(t) => (
                                t.text.split('\n').map(clean).collect::<Vec<_>>().join("\n"),
                                None,
                            ),
                            _ if peer < 0 => return Err(unexpected()),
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
                    if key.conversation_id != id
                        || key.message_id <= rows.last().map_or(0, |line: &Line| line.id)
                        || m.sender_id <= 0
                        || (peer > 0 && m.sender_id != peer && m.sender_id != self.uid)
                    {
                        return Err(unexpected());
                    }
                    let read = if m.sender_id == peer {
                        m.my_receipt.is_some_and(|r| r.read_at.is_some())
                    } else {
                        m.author_summary.is_some_and(|s| s.read == 1)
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
        if !ripple_wire::message_text::valid(&text, ripple_wire::message_text::MAX_TEXT_BYTES) {
            self.notice = "请输入有效消息，最多 4096 个 UTF-8 字节".into();
            return Ok(());
        }
        self.send_content(
            client,
            vault,
            Content::Text(pb::TextContent {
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
        match attachment::publish(item, async |method, payload| {
            client.authorized(vault, method, payload).await
        })
        .await?
        {
            Ok(content) => self.send_content(client, vault, content).await?,
            Err(e) => self.notice = message(&e),
        }
        Ok(())
    }

    pub async fn download<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        id: i64,
        save: Option<String>,
    ) -> io::Result<()> {
        let Some(file) = self
            .direct
            .rows
            .iter()
            .find(|row| row.id == id)
            .and_then(|row| row.file.clone())
        else {
            self.notice = "当前消息没有可用的附件".into();
            return Ok(());
        };
        if save.is_none() {
            let info = file.clone();
            if !client.dialog(move || crate::viewer::confirm(&info)).await? {
                return Ok(());
            }
        }
        let source = pb::download_chunk_request::Source::Message(pb::MessageKey {
            conversation_id: conversation(self.uid, self.direct.peer),
            message_id: id,
        });
        match attachment::download(&file, source, async |method, payload| {
            client.authorized(vault, method, payload).await
        })
        .await?
        {
            Ok(bytes) => {
                self.notice = if let Some(path) = save {
                    match tokio::task::spawn_blocking(move || {
                        attachment::write_new(
                            std::path::Path::new(path.trim().trim_matches('"')),
                            &bytes,
                        )
                    })
                    .await?
                    {
                        Ok(()) => "附件已保存".into(),
                        Err(e) => format!("无法保存附件 · {e}"),
                    }
                } else {
                    crate::viewer::show(file.mime_type, bytes).await
                };
            }
            Err(e) => self.notice = e,
        }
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
        let request = Request::SendMessage(pb::SendMessageRequest {
            conversation_id: id,
            client_message_id: operation(),
            body: Some(pb::MessageBody {
                content: Some(content),
            }),
        });
        match client
            .authorized(vault, Method::SendMessage, request)
            .await?
        {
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
        if ids.is_empty() || self.direct.peer <= 0 {
            return Ok(());
        }
        let id = conversation(self.uid, self.direct.peer);
        let request = Request::ReportRead(pb::ReportReadRequest {
            conversation_id: id,
            message_ids: ids.clone(),
        });
        match client
            .authorized(vault, Method::ReportRead, request)
            .await?
        {
            Response::ReportRead(reply) if reply.receipts.len() == ids.len() => {
                for line in &mut self.direct.rows {
                    if ids.contains(&line.id) {
                        line.read = true
                    }
                }
            }
            Response::Error(e) => self.notice = message(&e),
            _ => return Err(unexpected()),
        }
        Ok(())
    }
}
