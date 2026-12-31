use super::*;
use crate::operation;
use rl::{message_body::Content, SendMessageRequest, SendMessageResponse};
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Fixture {
    fn create() -> Self {
        Self(std::env::temp_dir().join(format!("ripple-tests-{}", uuid::Uuid::new_v4())))
    }
    fn store(&self) -> Store {
        Store::new(&self.0, &[3; 32], 10, &[2; 16], &[1; 32]).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn request(text: &str) -> SendMessageRequest {
    SendMessageRequest {
        client_message_id: operation(),
        conversation_id: conversation(10, 20),
        body: Some(rl::MessageBody {
            content: Some(Content::Text(rl::TextContent {
                text: text.into(),
                ..Default::default()
            })),
        }),
        ..Default::default()
    }
}
fn pair() -> (SendMessageRequest, SendMessageRequest) {
    let original = request("outbox plaintext fixture");
    let mut wire = request("immutable sealed packet fixture");
    wire.client_message_id = original.client_message_id.clone();
    wire.allow_pending = true;
    (original, wire)
}

#[test]
fn reopening_reuses_the_same_envelope_and_isolates_identities() {
    let temp = Fixture::create();
    let (original, wire) = pair();
    temp.store().enqueue(&original, &wire).unwrap();
    let mut db = temp.store();
    assert_eq!(
        db.pending().unwrap(),
        std::slice::from_ref(&original.client_message_id)
    );
    assert_eq!(db.retry(&original).unwrap().unwrap().wire, wire);
    let mut changed = original.clone();
    changed.body = wire.body.clone();
    assert_eq!(db.retry(&changed).err(), Some(Status::Invalid));
    assert!(Store::new(&temp.0, &[4; 32], 10, &[2; 16], &[1; 32])
        .unwrap()
        .rooms()
        .unwrap()
        .is_empty());
    assert!(Store::new(&temp.0, &[3; 32], 10, &[5; 16], &[1; 32])
        .unwrap()
        .rooms()
        .unwrap()
        .is_empty());
    assert!(Store::new(&temp.0, &[3; 32], 10, &[2; 16], &[6; 32])
        .unwrap()
        .retry(&original)
        .is_err());
    for entry in std::fs::read_dir(&temp.0).unwrap() {
        let data = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!data.windows(7).any(|bytes| bytes == b"fixture"));
    }
}

#[test]
fn a_tombstone_before_the_result_and_late_ack_cannot_revive_content() {
    let temp = Fixture::create();
    let (original, wire) = pair();
    let mut db = temp.store();
    db.enqueue(&original, &wire).unwrap();
    let entry = rl::SyncEvent {
        sync_seq: 1,
        update: Some(Update::Deleted(rl::MessagesDeleted {
            conversation_id: original.conversation_id,
            message_ids: vec![12],
        })),
    };
    let mut page = rl::GetUpdatesResponse {
        events: vec![entry],
        through_seq: 1,
        has_more: false,
    };
    validate(10, 0, &page).unwrap();
    page.events.push(rl::SyncEvent {
        sync_seq: 2,
        update: None,
    });
    page.through_seq = 2;
    assert!(validate(10, 0, &page).is_err());
    assert!(db.apply(0, &page).is_err());
    assert!(db.deleted(original.conversation_id).unwrap().is_empty());
    assert_eq!(temp.store().cursor(), Ok(0));
    page.events.pop();
    page.through_seq = 1;
    assert!(db.apply(0, &page).unwrap());
    assert!(!temp.store().apply(0, &page).unwrap());
    let sent = SendMessageResponse {
        client_message_id: original.client_message_id.clone(),
        state: SendState::Sent as i32,
        created_at: 123,
        key: Some(rl::MessageKey {
            conversation_id: wire.conversation_id,
            message_id: 12,
        }),
        failure: 0,
    };
    assert!(db.record(&sent).unwrap());
    assert!(!db
        .record(&SendMessageResponse {
            state: SendState::Accepted as i32,
            key: None,
            created_at: 0,
            ..sent
        })
        .unwrap());
    let rows = temp.store().records(wire.conversation_id).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].deleted && rows[0].body.content.is_none());
    assert_eq!(rows[0].state, SendState::Sent);
    assert_eq!(db.cursor(), Ok(1));
    db.acknowledge(&wire.client_message_id).unwrap();
    assert_eq!(db.deleted(wire.conversation_id).unwrap(), [12]);
    assert!(db.records(wire.conversation_id).unwrap().is_empty());
}

#[test]
fn cursor_cannot_skip_a_hole_or_spin_on_an_empty_page() {
    let mut page = rl::GetUpdatesResponse {
        events: vec![],
        through_seq: 3,
        has_more: true,
    };
    assert!(validate(10, 3, &page).is_err());
    page.events.push(rl::SyncEvent {
        sync_seq: 5,
        update: Some(Update::Suppressed(rl::Suppressed::default())),
    });
    page.through_seq = 5;
    assert!(validate(10, 3, &page).is_err());
    assert_eq!(validate(10, 4, &page), Ok(()));
    page.through_seq = 6;
    assert!(validate(10, 4, &page).is_err());
}

#[test]
fn history_can_prove_a_send_before_inbox_and_only_the_sender_can_acknowledge() {
    let fixture = Fixture::create();
    let mut db = fixture.store();
    let (plain, wire) = pair();
    db.enqueue(&plain, &wire).unwrap();
    let id = wire.conversation_id;
    let op = &wire.client_message_id;
    db.record(&SendMessageResponse {
        client_message_id: op.clone(),
        state: SendState::Accepted as i32,
        ..Default::default()
    })
    .unwrap();
    let mut page = rl::GetHistoryResponse {
        messages: vec![rl::ChatMessage {
            key: Some(rl::MessageKey {
                conversation_id: id,
                message_id: 6,
            }),
            created_at: 77,
            client_message_id: op.clone(),
            sender_id: 20,
            body: plain.body,
            author_summary: Some(rl::ReceiptSummary {
                recipients: 1,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    db.history(id, &page).unwrap();
    db.acknowledge(op).unwrap();
    assert_eq!(db.records(id).unwrap()[0].state, SendState::Accepted);
    page.messages[0].sender_id = 10;
    db.history(id, &page).unwrap();
    assert_eq!(db.records(id).unwrap()[0].message_id, 6);
    db.acknowledge(op).unwrap();
    assert!(db.records(id).unwrap().is_empty());
    assert_eq!(db.cursor(), Ok(0));
}
