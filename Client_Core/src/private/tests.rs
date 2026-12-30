use super::*;
use crate::{operation, valid_chat_message};

fn device() -> Device {
    let mut d = Device::default();
    d.install(&envelope::generate()).unwrap();
    d
}

#[test]
fn grants_bind_original_message_and_destination_without_mutating_the_envelope() {
    let author = device();
    let old = device();
    let new = device();
    let other = device();
    let op = operation();
    let context = Context {
        room: conversation(23, 42),
        author: 23,
        operation: Some(&op),
    };
    let payload = text("authorized").encode_to_vec().unwrap();
    for file in [vec![], operation()] {
        let sealed = context
            .seal(
                &author.secret,
                devices(&[(&author, 23), (&old, 42)]),
                file,
                &payload,
            )
            .unwrap();
        let original = sealed.clone();
        let row = |source: &Device| rl::HistoryGrant {
            key: Some(rl::MessageKey {
                conversation_id: context.room,
                message_id: 7,
            }),
            ticket: operation(),
            source_key: source.public.clone(),
            ..Default::default()
        };
        let grant = context
            .rewrap(&old.secret, &sealed, None, &new.public, row(&old))
            .unwrap();
        let read = |device: &Device, grant: &rl::HistoryGrant| {
            context.open_granted(&device.secret, &device.public, &sealed, Some(grant))
        };
        assert_eq!(read(&new, &grant).unwrap().as_slice(), payload.as_slice());
        assert!(read(&other, &grant).is_err());
        let mut moved = grant.clone();
        moved.key.as_mut().unwrap().message_id += 1;
        assert!(read(&new, &moved).is_err());
        let next = context
            .rewrap(&new.secret, &sealed, Some(&grant), &other.public, row(&new))
            .unwrap();
        assert_eq!(read(&other, &next).unwrap().as_slice(), payload.as_slice());
        assert_eq!(sealed, original);
        let mut broken = sealed.clone();
        broken.ciphertext[12] ^= 1;
        assert!(matches!(
            context.rewrap(&old.secret, &broken, None, &new.public, row(&old)),
            Err(Status::PermissionDenied)
        ));
        assert!(matches!(
            context.rewrap(&old.secret, &sealed, None, &[], row(&old)),
            Err(Status::Invalid)
        ));
    }
}

fn devices(keys: &[(&Device, i32)]) -> Vec<rl::DeviceKey> {
    let mut rows: Vec<_> = keys
        .iter()
        .map(|(device, user_id)| rl::DeviceKey {
            public_key: device.public.clone(),
            user_id: *user_id,
        })
        .collect();
    rows.sort_by(|a, b| a.public_key.cmp(&b.public_key));
    rows
}

fn incoming(op: &[u8], body: rl::MessageBody) -> rl::ChatMessage {
    rl::ChatMessage {
        key: Some(rl::MessageKey {
            conversation_id: conversation(23, 42),
            message_id: 7,
        }),
        sender_id: 23,
        client_message_id: op.into(),
        created_at: 2000,
        body: Some(body),
        my_receipt: Some(rl::Receipt {
            user_id: 42,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn sender_and_listed_devices_only_can_open_the_body() {
    let mut author = device();
    let mut phone = device();
    let mut desktop = device();
    let mut replacement = device();
    let op = operation();
    let ctx = Context {
        room: conversation(23, 42),
        author: 23,
        operation: Some(&op),
    };
    let recipients = devices(&[(&author, 23), (&phone, 42), (&desktop, 42)]);
    let expected = text("hello, 🌊\nsecond line");
    let payload = expected.encode_to_vec().unwrap();
    let sealed = ctx
        .seal(&author.secret, recipients.clone(), vec![], &payload)
        .unwrap();
    let second = ctx
        .seal(&author.secret, recipients, vec![], &payload)
        .unwrap();
    assert_ne!(sealed.ciphertext, second.ciphertext);
    let message = incoming(
        &op,
        rl::MessageBody {
            content: Some(Content::Sealed(sealed.clone())),
        },
    );
    for local in [&mut author, &mut phone, &mut desktop] {
        let mut row = message.clone();
        local.receive(&mut row).unwrap();
        assert_eq!(row.body.as_ref(), Some(&expected));
    }
    let mut row = message.clone();
    replacement.receive(&mut row).unwrap();
    assert_eq!(row.body, Some(text(UNAVAILABLE)));
    assert_eq!(replacement.issues.get(&row), Some(MessageIssue::MissingKey));
    assert_eq!(phone.issues.get(&row), None);
    for altered in [
        Context {
            room: conversation(23, 51),
            ..ctx
        },
        Context { author: 42, ..ctx },
        Context {
            operation: Some(&operation()),
            ..ctx
        },
        Context {
            operation: None,
            ..ctx
        },
    ] {
        assert!(altered.open(&phone.secret, &phone.public, &sealed).is_err());
    }
    let mut altered = sealed.clone();
    altered
        .keys
        .retain(|slot| slot.public_key != desktop.public);
    assert!(ctx.open(&phone.secret, &phone.public, &altered).is_err());
    let mut altered = sealed;
    altered.ciphertext[15] ^= 1;
    let mut row = incoming(
        &op,
        rl::MessageBody {
            content: Some(Content::Sealed(altered)),
        },
    );
    phone.receive(&mut row).unwrap();
    assert_eq!(row.body, Some(text(INVALID)));
    assert_eq!(phone.issues.get(&row), Some(MessageIssue::Invalid));
    let mut clear = incoming(&op, expected);
    phone.receive(&mut clear).unwrap();
    assert_eq!(clear.body, Some(text(INVALID)));
}

#[test]
fn own_devices_can_open_only_their_dialog_drafts() {
    let sender = device();
    let other = device();
    let peer = device();
    let context = Context {
        room: conversation(23, 42),
        author: 23,
        operation: None,
    };
    let keys = devices(&[(&sender, 23), (&other, 23)]);
    let data = "a".repeat(MAX_DRAFT_BYTES);
    let sealed = context
        .seal(&sender.secret, keys, vec![], data.as_bytes())
        .unwrap();
    let mut state = rl::DialogState {
        conversation_id: context.room,
        draft: format!(
            "{DRAFT_PREFIX}{}",
            STANDARD.encode(sealed.encode_to_vec().unwrap())
        ),
        ..Default::default()
    };
    assert_eq!(other.draft(23, &state), Some(data));
    assert_eq!(peer.draft(42, &state), None);
    assert_eq!(other.draft(42, &state), None);
    state.conversation_id = conversation(23, 71);
    assert_eq!(other.draft(23, &state), None);
    state.draft = "clear text".into();
    assert_eq!(other.draft(23, &state), None);
}

#[test]
fn call_metadata_is_a_server_only_exception_for_human_chats() {
    let op = operation();
    let mut local = device();
    let call = rl::CallRecord {
        call_id: op.clone(),
        kind: rl::CallKind::Voice as i32,
        result: rl::CallState::Ended as i32,
        started_at: 100,
        duration_ms: 1234,
    };
    for record in [
        call.clone(),
        rl::CallRecord {
            kind: rl::CallKind::Video as i32,
            ..call.clone()
        },
        rl::CallRecord {
            result: rl::CallState::Missed as i32,
            duration_ms: 0,
            ..call.clone()
        },
    ] {
        let body = rl::MessageBody {
            content: Some(Content::Call(record)),
        };
        assert!(attachment(&body).is_err());
        let mut row = incoming(&op, body.clone());
        local.receive(&mut row).unwrap();
        assert_eq!(row.body.as_ref(), Some(&body));
        assert!(valid_chat_message(&row, 42, conversation(23, 42), true));
        row.key.as_mut().unwrap().conversation_id = 17;
        assert_eq!(local.receive(&mut row), Err(Status::Protocol));
    }
    for record in [
        rl::CallRecord {
            result: rl::CallState::Accepted as i32,
            ..call.clone()
        },
        rl::CallRecord {
            result: rl::CallState::Cancelled as i32,
            ..call.clone()
        },
        rl::CallRecord {
            call_id: operation(),
            ..call
        },
    ] {
        let mut row = incoming(
            &op,
            rl::MessageBody {
                content: Some(Content::Call(record)),
            },
        );
        assert_eq!(local.receive(&mut row), Err(Status::Protocol));
    }
}
