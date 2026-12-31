//! Per-account text drafts. A positive room is a private peer, a negative room is a group.
use super::{direct::conversation, home::Home, *};
use std::collections::HashMap;

#[cfg(test)]
mod tests;

pub(super) const MAX_DRAFT_BYTES: usize = 16_384;

#[derive(Default)]
struct Entry {
    revision: i64,
    remote: String,
    local: Option<String>,
    concurrent: bool,
}

impl Entry {
    fn text(&self) -> &str {
        self.local.as_deref().unwrap_or(&self.remote)
    }

    fn edit(&mut self, text: &str) {
        // Clearing a sent message must never erase newer text written on another device.
        if text == self.remote || (text.is_empty() && self.concurrent) {
            self.local = None;
            self.concurrent = false;
        } else {
            self.local = Some(text.to_owned());
        }
    }

    fn merge(&mut self, state: rl::DialogState) {
        if state.revision <= self.revision {
            return;
        }
        if let Some(local) = &self.local {
            if *local == state.draft || (local.is_empty() && self.remote != state.draft) {
                self.local = None;
                self.concurrent = false;
            } else if self.remote != state.draft {
                self.concurrent = true;
            }
        }
        self.remote = state.draft;
        self.revision = state.revision;
    }
}

#[derive(Default)]
pub(super) struct Drafts {
    cursor: i64,
    rooms: HashMap<i32, Entry>,
}

fn room_key(uid: i32, id: i64) -> io::Result<i32> {
    let low = id as i32;
    let high = (id >> 32) as i32;
    if low > 0 && high == 0 {
        return Ok(-low);
    }
    if high > low && low > 0 && (uid == low || uid == high) {
        return Ok(if uid == high { low } else { high });
    }
    Err(unexpected())
}

impl Drafts {
    pub fn revision(&self, room: i32) -> i64 {
        self.rooms.get(&room).map_or(0, |entry| entry.revision)
    }

    pub fn text(&self, room: i32) -> &str {
        self.rooms.get(&room).map_or("", Entry::text)
    }

    pub fn dirty(&self, room: i32) -> bool {
        self.rooms.get(&room).is_some_and(|e| e.local.is_some())
    }

    fn pending(&self) -> Vec<i32> {
        self.rooms
            .iter()
            .filter_map(|(&room, entry)| entry.local.is_some().then_some(room))
            .collect()
    }

    fn patch(&self, uid: i32, room: i32) -> Option<rl::DialogPatch> {
        let entry = self.rooms.get(&room)?;
        Some(rl::DialogPatch {
            conversation_id: conversation(uid, room),
            expected_revision: entry.revision,
            draft: Some(entry.local.clone()?),
            ..Default::default()
        })
    }

    fn apply(
        &mut self,
        uid: i32,
        page: rl::SyncDialogsResponse,
        writing: Option<i32>,
    ) -> io::Result<bool> {
        let valid = match writing {
            Some(_) => !page.more && page.dialogs.len() == 1,
            None => {
                !page.conflict
                    && page.dialogs.len() <= 16
                    && (!page.more || !page.dialogs.is_empty())
            }
        };
        if !valid {
            return Err(unexpected());
        }
        for state in page.dialogs {
            let room = room_key(uid, state.conversation_id)?;
            if state.draft.len() > MAX_DRAFT_BYTES || state.draft.contains('\0') {
                return Err(unexpected());
            }
            let entry = self.rooms.entry(room).or_default();
            if let Some(expected) = writing {
                if room != expected
                    || state.revision <= entry.revision
                    || (!page.conflict && state.draft != entry.text())
                {
                    return Err(unexpected());
                }
            } else {
                // Write replies represent just one room. Only a paged read can advance this cursor.
                if state.revision <= self.cursor {
                    return Err(unexpected());
                }
                self.cursor = state.revision;
            }
            entry.merge(state);
        }
        Ok(page.more)
    }
}

impl Home {
    pub async fn flush_drafts<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        for room in self.drafts.pending() {
            self.save_draft(client, vault, room).await?;
        }
        if !self.drafts.pending().is_empty() {
            return Err(io::Error::other("Some draft changes could not be synced."));
        }
        Ok(())
    }

    pub fn edit_draft(&mut self, room: i32, text: &str) {
        if text.len() > MAX_DRAFT_BYTES || text.contains('\0') {
            self.notice = "草稿不能包含空字符，最多 16384 个 UTF-8 字节".into();
            return;
        }
        let entry = self.drafts.rooms.entry(room).or_default();
        entry.edit(text);
        if text != entry.text() {
            self.notice = "已保留另一台设备上的新草稿".into();
        }
    }

    // A status reply may win the race with history, and a deletion may hide the echo entirely.
    // The protected marker identifies the exact editor revision even if its body was erased.
    pub async fn settle_submission<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        room: i32,
        records: &[ripple_client_core::DeliveryRecord],
        echoed: impl Fn(&Vec<u8>) -> bool,
    ) -> io::Result<()> {
        let Some(item) = vault.submission(room) else {
            return Ok(());
        };
        if item.matches(self.drafts.revision(room), self.drafts.text(room)) {
            if let Some(record) = records
                .iter()
                .find(|record| record.operation == item.operation)
            {
                if record.deleted || record.state == rl::SendState::Sent || echoed(&item.operation)
                {
                    self.edit_draft(room, "");
                    self.save_draft(client, vault, room).await?;
                } else if record.state != rl::SendState::Failed {
                    return Ok(());
                }
            }
        }
        // No matching row means the process stopped before the core could durably enqueue.
        vault.set_submission(room, None)
    }

    pub async fn pull_drafts<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<()> {
        loop {
            let request = Request::SyncDialogs(rl::SyncDialogsRequest {
                after_revision: self.drafts.cursor,
                patch: None,
            });
            match client.authorized(vault, request).await? {
                Response::SyncDialogs(page) => {
                    if !self.drafts.apply(self.uid, page, None)? {
                        for room in vault.submitted_rooms() {
                            let records = client
                                .core
                                .delivery_records(room)
                                .map_err(connection_error)?;
                            self.settle_submission(client, vault, room, &records, |_| false)
                                .await?;
                        }
                        return Ok(());
                    }
                }
                Response::Error(e) => {
                    self.notice = format!("无法同步草稿 · {}", home::message(&e));
                    return Ok(());
                }
                _ => return Err(unexpected()),
            }
        }
    }

    pub async fn save_draft<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
        room: i32,
    ) -> io::Result<()> {
        // Rebase only the text field after a revision conflict. Never retry indefinitely.
        for _ in 0..3 {
            let Some(patch) = self.drafts.patch(self.uid, room) else {
                return Ok(());
            };
            let clearing = patch.draft.as_deref() == Some("");
            let request = Request::SyncDialogs(rl::SyncDialogsRequest {
                after_revision: 0,
                patch: Some(patch),
            });
            match client.authorized(vault, request).await? {
                Response::SyncDialogs(page) => {
                    self.drafts.apply(self.uid, page, Some(room))?;
                    if clearing && !self.drafts.text(room).is_empty() {
                        self.notice = "已保留另一台设备上的新草稿".into();
                    }
                }
                Response::Error(e) => {
                    self.notice = format!("草稿暂未同步 · {}", home::message(&e));
                    return Ok(());
                }
                _ => return Err(unexpected()),
            }
        }
        if self.drafts.dirty(room) {
            self.notice = "草稿暂未同步，稍后将重试".into();
        }
        Ok(())
    }
}
