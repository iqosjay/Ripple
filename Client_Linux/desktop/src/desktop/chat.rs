pub(super) mod outbox;

use super::*;
use ripple_client_core::{
    rl::{download_chunk_request::Source, message_body::Content, request::Payload},
    room_conversation, GroupOptions,
};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct History {
    cursor: Vec<u8>,
    messages: BTreeMap<i64, rl::ChatMessage>,
}

fn content(m: &rl::ChatMessage) -> Option<&Content> {
    m.body.as_ref()?.content.as_ref()
}

pub(super) fn summary(m: &rl::ChatMessage) -> String {
    match content(m) {
        Some(Content::Text(t)) => t.text.clone(),
        Some(Content::Image(_)) => "[图片]".into(),
        Some(Content::Audio(_)) => "[音频]".into(),
        Some(Content::Call(call)) => ripple_cli::call_summary(call),
        Some(Content::File(f)) if f.mime_type == "video/mp4" => "[视频]".into(),
        _ => "[消息]".into(),
    }
}

fn media(m: &rl::ChatMessage) -> Option<&rl::FileInfo> {
    match content(m)? {
        Content::Image(i) => i.image.as_ref(),
        Content::Audio(a) => a.file.as_ref(),
        Content::File(f) => Some(f),
        _ => None,
    }
}

fn message(m: &rl::ChatMessage, uid: i32, name: &str) -> Value {
    let kind = match content(m) {
        Some(Content::Text(_)) => "text",
        Some(Content::Image(_)) => "image",
        Some(Content::Audio(_)) => "audio",
        Some(Content::Call(call)) if call.kind() == rl::CallKind::Video => "video_call",
        Some(Content::Call(_)) => "voice_call",
        Some(Content::File(f)) if f.mime_type == "video/mp4" => "video",
        Some(Content::File(_)) => "file",
        _ => "system",
    };
    let read = if m.sender_id == uid {
        m.author_summary.is_some_and(|s| s.read > 0)
    } else {
        m.my_receipt.is_some_and(|r| r.read_at.is_some())
    };
    json!({"id":m.key.map(|k|k.message_id), "sender":m.sender_id, "name":name,"text":summary(m),
        "time":m.created_at, "read":read, "kind":kind, "mime":media(m).map_or("",|f|&f.mime_type)})
}

fn load(c: &mut Client, room: i32, cursor: &[u8]) -> Result<rl::GetHistoryResponse> {
    let method = Method::GetHistory as i32;
    let reply = if room > 0 {
        c.direct(method, room, &[], "", cursor, &[], false, 0, 0)?
    } else {
        c.group(method, -room, &[], "", cursor, "", &[], 0, 0)?
    };
    let Reply::GetHistory(page) = reply else {
        return Err(Status::Protocol);
    };
    Ok(page)
}

impl Session {
    pub(super) fn close(&mut self) {
        self.room = 0;
        self.members.clear();
        self.history = History::default();
        self.reload = false;
    }

    pub(super) fn chat(&mut self, c: &mut Client, req: &Request) -> Result {
        let room = req.int("room")?;
        if req.op() == "open" {
            self.close();
            if room != 0 {
                self.room = room;
                self.reload = true;
            }
            return Ok(());
        }
        if room == 0 {
            return Err(Status::Invalid);
        }
        match req.op() {
            "older" if room == self.room && !self.history.cursor.is_empty() => {
                return self.history(c, true)
            }
            "draft" => {
                let text = req.string("text")?;
                let state = self.dialogs.get(&room);
                if state.map_or("", |d| d.draft.as_str()) == text {
                    return Ok(());
                }
                let revision = state.map_or(0, |d| d.revision);
                let Reply::SyncDialogs(reply) = c.dialogs(room, revision, Some(text), 0, 0, -2)?
                else {
                    return Err(Status::Protocol);
                };
                self.dialogs.insert(
                    room,
                    reply.dialogs.into_iter().next().ok_or(Status::Protocol)?,
                );
                self.dirty = true;
                if reply.conflict {
                    return Err(Status::Unavailable);
                }
                return Ok(());
            }
            "send" => {
                let text = req.string("text")?;
                if room > 0 {
                    let op = operation();
                    if room > 1 && room == self.room {
                        self.publish_history(c, false, Some(outbox::sending(c, &op, Some(text))))?;
                    }
                    let outcome = c
                        .direct(
                            Method::SendMessage as i32,
                            room,
                            &op,
                            text,
                            &[],
                            &[],
                            false,
                            0,
                            0,
                        )
                        .map(|_| ());
                    self.submitted(c, room, outcome)?;
                } else {
                    c.group(
                        Method::SendMessage as i32,
                        -room,
                        &operation(),
                        text,
                        &[],
                        "",
                        &[],
                        0,
                        0,
                    )?;
                }
            }
            "read" => {
                let ids = req.0["ids"]
                    .as_array()
                    .ok_or(Status::Invalid)?
                    .iter()
                    .map(|v| v.as_i64().ok_or(Status::Invalid))
                    .collect::<Result<Vec<_>>>()?;
                if ids.is_empty() {
                    return Err(Status::Invalid);
                }
                for chunk in ids.chunks(32) {
                    if room > 0 {
                        c.direct(
                            Method::ReportRead as i32,
                            room,
                            &[],
                            "",
                            &[],
                            chunk,
                            false,
                            0,
                            0,
                        )?;
                    } else {
                        c.group_with(
                            Method::ReportRead as i32,
                            -room,
                            &[],
                            "",
                            &[],
                            "",
                            &[],
                            0,
                            0,
                            GroupOptions {
                                read_ids: chunk,
                                ..Default::default()
                            },
                        )?;
                    }
                }
            }
            "attach" => {
                let path = Path::new(req.string("path")?);
                let op = operation();
                if room > 1 && room == self.room {
                    self.publish_history(c, false, Some(outbox::sending(c, &op, None)))?;
                }
                let outcome = desktop_media::upload(c, room, &op, path);
                self.submitted(c, room, outcome)?;
            }
            "download" if room == self.room => {
                let msg = self
                    .history
                    .messages
                    .get(&req.id()?)
                    .ok_or(Status::NotFound)?;
                let f = media(msg).ok_or(Status::Invalid)?;
                let bytes = c.download(
                    Source::Message(msg.key.ok_or(Status::Protocol)?),
                    &f.file_id,
                    &f.sha256,
                    f.size_bytes as usize,
                )?;
                return desktop_media::save(Path::new(req.string("path")?), &bytes)
                    .map_err(|_| Status::Invalid);
            }
            _ => return Err(Status::Invalid),
        }
        self.dirty = true;
        self.reload |= room == self.room;
        Ok(())
    }

    fn submitted(&mut self, c: &Client, room: i32, outcome: Result) -> Result {
        if room <= 1 {
            return outcome;
        }
        // A transport timeout after durable submission is owned by the outbox.
        // Keep its bubble and let the core query the same UUID on reconnect.
        if room == self.room {
            self.publish_history(c, false, None)?;
        }
        self.dirty = true;
        self.reload |= room == self.room;
        match outcome {
            Err(Status::Pending) => Ok(()),
            other => other,
        }
    }

    pub(super) fn group_tip(&mut self, c: &mut Client, room: i32) -> Result {
        let mut page = load(c, room, &[])?;
        let changes = c.take_profile_changes();
        if changes.access_changed {
            self.invalidate_profiles();
            self.dirty = true;
            return Ok(());
        }
        self.dirty |= !changes.is_empty();
        self.set_tip(room, page.messages.pop());
        if self.group_jobs.is_empty() {
            self.publish();
        }
        Ok(())
    }

    fn set_tip(&mut self, room: i32, tip: Option<rl::ChatMessage>) {
        let hidden = self.dialogs.get(&room).is_some_and(|state| {
            state.draft.is_empty()
                && state.hidden_through
                    >= tip.as_ref().and_then(|m| m.key).map_or(0, |k| k.message_id)
        });
        let rows = self.home["rooms"].as_array_mut();
        if hidden {
            if let Some(rows) = rows {
                rows.retain(|r| r["room"] != room);
            }
        } else if let Some(row) = rows.and_then(|rows| rows.iter_mut().find(|r| r["room"] == room))
        {
            row["preview"] = json!(tip.as_ref().map_or_else(String::new, summary));
            row["time"] = json!(tip.as_ref().map_or(0, |m| m.created_at));
        } else if tip.is_some() {
            // A new group message can make a previously hidden dialog visible again.
            self.dirty = true;
        }
        match tip {
            Some(m) => {
                self.tips.insert(room, m);
            }
            None => {
                self.tips.remove(&room);
            }
        }
    }

    pub(super) fn history(&mut self, c: &mut Client, older: bool) -> Result {
        let room = self.room;
        if room < 0 && !older {
            let Reply::ListMembers(list) = c.group(
                Method::ListMembers as i32,
                -room,
                &[],
                "",
                &[],
                "",
                &[],
                0,
                0,
            )?
            else {
                return Err(Status::Protocol);
            };
            self.members = list
                .members
                .into_iter()
                .filter_map(|m| m.user)
                .map(|u| (u.user_id, u.nickname))
                .collect();
        }
        let page = load(c, room, if older { &self.history.cursor } else { &[] })?;
        let changes = c.take_profile_changes();
        if changes.access_changed {
            self.invalidate_profiles();
            self.dirty = true;
            self.reload = true;
            return Ok(());
        }
        self.dirty |= !changes.is_empty();
        if !older && room < 0 {
            self.group_jobs.retain(|r| *r != room);
            self.set_tip(room, page.messages.last().cloned());
            self.publish();
        }
        let mut delivered = Vec::new();
        let rows = &mut self.history.messages;
        let first = page
            .messages
            .first()
            .and_then(|m| m.key)
            .map(|k| k.message_id);
        let has_previous = !older
            && page.page.as_ref().is_some_and(|p| p.has_more)
            && first.is_some_and(|id| {
                rows.contains_key(&id) && rows.keys().next().is_some_and(|min| *min < id)
            });
        if !older {
            if has_previous {
                rows.retain(|id, _| Some(*id) < first);
            } else {
                rows.clear();
            }
        }
        if !has_previous {
            self.history.cursor = page.page.map(|p| p.next_cursor).unwrap_or_default();
        }
        for m in page.messages {
            let id = m.key.ok_or(Status::Protocol)?.message_id;
            if room > 0
                && m.sender_id == room
                && m.my_receipt.is_some_and(|r| r.delivered_at.is_none())
            {
                delivered.push(id);
            }
            rows.insert(id, m);
        }
        self.publish_history(c, older, None)?;
        for chunk in delivered.chunks(32) {
            c.call(Payload::ReportDelivered(rl::ReportDeliveredRequest {
                conversation_id: room_conversation(c.user_id(), room),
                message_ids: chunk.to_vec(),
            }))?;
        }
        Ok(())
    }

    fn publish_history(&mut self, c: &Client, older: bool, submitting: Option<Value>) -> Result {
        let room = self.room;
        let rows = &mut self.history.messages;
        let local = if room > 1 {
            outbox::reconcile(c, room, rows, !self.history.cursor.is_empty())?
        } else {
            Vec::new()
        };
        let mut messages: Vec<_> = rows
            .values()
            .map(|m| {
                let name = self
                    .names
                    .get(&m.sender_id)
                    .or_else(|| self.members.get(&m.sender_id))
                    .cloned()
                    .unwrap_or_else(|| format!("ID {}", m.sender_id));
                let mut row = message(m, c.user_id(), &name);
                if c.message_issues().get(m) == Some(ripple_client_core::MessageIssue::MissingKey) {
                    row["missing"] = json!(true);
                }
                row
            })
            .collect();
        messages.extend(local);
        messages.extend(submitting);
        emit(
            json!({"event":"history","room":room,"older":older,"more":!self.history.cursor.is_empty(),"messages":messages}),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_see_call_duration_without_an_attachment() {
        for (kind, tag, title) in [
            (rl::CallKind::Voice, "voice_call", "语音通话"),
            (rl::CallKind::Video, "video_call", "视频通话"),
        ] {
            let msg = rl::ChatMessage {
                sender_id: 10001,
                body: Some(rl::MessageBody {
                    content: Some(Content::Call(rl::CallRecord {
                        result: rl::CallState::Ended as i32,
                        kind: kind as i32,
                        duration_ms: 125_000,
                        ..Default::default()
                    })),
                }),
                ..Default::default()
            };
            for viewer in [10001, 10002] {
                let row = message(&msg, viewer, "peer");
                assert_eq!(row["kind"], tag);
                assert_eq!(row["text"], format!("{title}  02:05"));
                assert_eq!(row["mime"], "");
            }
            assert!(media(&msg).is_none());
        }
    }

    #[test]
    fn read_receipts_are_specific_to_the_viewer() {
        let mut msg = rl::ChatMessage {
            sender_id: 10001,
            my_receipt: Some(rl::Receipt {
                read_at: Some(1),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(message(&msg, 10002, "peer")["read"], true);
        assert_eq!(message(&msg, 10001, "me")["read"], false);
        msg.my_receipt = None;
        msg.author_summary = Some(rl::ReceiptSummary {
            read: 1,
            recipients: 2,
            delivered: 2,
        });
        assert_eq!(message(&msg, 10002, "peer")["read"], false);
        assert_eq!(message(&msg, 10001, "me")["read"], true);
    }

    #[test]
    fn a_room_switch_discards_media_handles_and_pagination_state() {
        let mut s = Session {
            room: -12,
            reload: true,
            ..Session::default()
        };
        s.members.insert(10001, "user".to_string());
        s.history.cursor = vec![1; 16];
        s.history.messages.insert(1, rl::ChatMessage::default());
        s.close();
        assert_eq!(s.room, 0);
        assert!(
            s.members.is_empty() && s.history.cursor.is_empty() && s.history.messages.is_empty()
        );
        assert!(!s.reload);
    }
}
