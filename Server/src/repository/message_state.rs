//! Shared private-chat rules. Apply a whole RPC to scratch state before either store commits.
use aws_lc_rs::digest::{digest, SHA256};
use ripple_wire::rl::{self, ErrorCode};
use rl_runtime::Wire;

use crate::{common::clock::unix_millis, service::conversation_service::PrivateChat};

pub(super) fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    digest(&SHA256, bytes).as_ref().try_into().expect("SHA-256")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventKind {
    Message = 1,
    Receipt = 2,
    Deleted = 3,
}

#[derive(Clone, Copy)]
pub(super) struct EventRef {
    pub viewer: i32,
    pub id: i64,
    pub kind: EventKind,
}

#[derive(Clone, Copy)]
pub(crate) enum Action<'a> {
    Delivered,
    Read,
    Delete(&'a rl::DeleteMessagesRequest),
}

type Operation<'a> = (&'a [u8], [u8; 32]);

impl Action<'_> {
    pub(super) fn operation(&self) -> Result<Option<Operation<'_>>, ErrorCode> {
        Ok(match self {
            Self::Delete(input) => Some((
                &input.operation_id,
                fingerprint(&input.encode_to_vec().map_err(|_| ErrorCode::Internal)?),
            )),
            _ => None,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct MessageState {
    pub key: rl::MessageKey,
    pub author: i32,
    pub reader: i32,
    pub author_deleted: bool,
    pub reader_deleted: bool,
    pub delivered_at: Option<i64>,
    pub read_at: Option<i64>,
}

impl MessageState {
    pub(super) fn new(chat: PrivateChat, id: i64, author: i32) -> Result<Self, ErrorCode> {
        Ok(Self {
            key: rl::MessageKey {
                conversation_id: chat.id,
                message_id: id,
            },
            author,
            reader: chat.members[1 - chat.index(author)?],
            author_deleted: false,
            reader_deleted: false,
            delivered_at: None,
            read_at: None,
        })
    }

    pub(crate) fn visible(&self, viewer: i32) -> bool {
        (viewer == self.author && !self.author_deleted)
            || (viewer == self.reader && !self.reader_deleted)
    }

    pub(crate) fn receipt(&self) -> rl::Receipt {
        rl::Receipt {
            key: Some(self.key),
            user_id: self.reader,
            delivered_at: self.delivered_at,
            read_at: self.read_at,
        }
    }

    pub(crate) fn summary(&self) -> rl::ReceiptSummary {
        rl::ReceiptSummary {
            recipients: 1,
            delivered: self.delivered_at.is_some().into(),
            read: self.read_at.is_some().into(),
        }
    }
}

#[derive(Default)]
pub(super) struct Changes {
    pub events: Vec<EventRef>,
    pub receipts: Vec<rl::Receipt>,
    pub erase: Vec<i64>,
}

impl Changes {
    pub(super) fn plan(
        actor: i32,
        action: Action<'_>,
        states: impl IntoIterator<Item = MessageState>,
    ) -> Result<Self, ErrorCode> {
        let now = unix_millis();
        let mut changes = Self::default();
        for mut state in states {
            let id = state.key.message_id;
            match action {
                Action::Delete(input) => {
                    if input.for_everyone && actor != state.author {
                        return Err(ErrorCode::PermissionDenied);
                    }
                    if !state.visible(actor) && !input.for_everyone {
                        continue;
                    }
                    if state.author_deleted && state.reader_deleted {
                        continue;
                    }
                    for viewer in [state.author, state.reader] {
                        if state.visible(viewer) && (viewer == actor || input.for_everyone) {
                            changes.events.push(EventRef {
                                viewer,
                                id,
                                kind: EventKind::Deleted,
                            });
                        }
                    }
                    if input.for_everyone || state.author_deleted || state.reader_deleted {
                        changes.erase.push(id);
                    }
                }
                Action::Read | Action::Delivered => {
                    if !state.visible(actor) {
                        return Err(ErrorCode::NotFound);
                    }
                    if actor != state.reader {
                        return Err(ErrorCode::PermissionDenied);
                    }
                    let previous = state.receipt();
                    let delivered_at = *state.delivered_at.get_or_insert(now);
                    if matches!(action, Action::Read) {
                        state.read_at.get_or_insert(now.max(delivered_at));
                    }
                    let receipt = state.receipt();
                    changes.receipts.push(receipt);
                    if previous != receipt {
                        for viewer in [state.author, state.reader] {
                            if state.visible(viewer) {
                                changes.events.push(EventRef {
                                    viewer,
                                    id,
                                    kind: EventKind::Receipt,
                                });
                            }
                        }
                    }
                }
            }
        }
        Ok(changes)
    }
}
