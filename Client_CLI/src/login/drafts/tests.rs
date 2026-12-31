use super::*;
use crate::console::{display_input, Editor};
use ripple_wire::{rl::frame::Packet, write_frame};

const UID: i32 = 12000;
const PEER: i32 = 10001;

fn page(room: i32, revision: i64, text: &str) -> rl::SyncDialogsResponse {
    rl::SyncDialogsResponse {
        dialogs: vec![rl::DialogState {
            conversation_id: conversation(UID, room),
            revision,
            draft: text.to_owned(),
            hidden_through: -1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn private_and_group_keys_are_distinct_and_reject_unrelated_accounts() {
    for room in [1, PEER, -PEER, 14123, -1, -i32::MAX] {
        assert_eq!(room_key(UID, conversation(UID, room)).unwrap(), room);
    }
    for id in [
        0,
        -1,
        conversation(PEER, 14123),
        conversation(UID, UID),
        1 << 32,
    ] {
        assert!(room_key(UID, id).is_err());
    }
}

#[test]
fn a_write_never_skips_another_devices_edits_during_paging() {
    let mut home = Home::new(UID);
    let mut first = page(PEER, 1, " 你好\n🌊 ");
    first.more = true;
    assert!(home.drafts.apply(UID, first, None).unwrap());
    assert_eq!(home.drafts.text(PEER), " 你好\n🌊 ");
    home.edit_draft(PEER, "local");
    home.drafts
        .apply(UID, page(PEER, 4, "local"), Some(PEER))
        .unwrap();
    assert_eq!(home.drafts.cursor, 1);
    home.drafts
        .apply(UID, page(-PEER, 2, "group"), None)
        .unwrap();
    home.drafts
        .apply(UID, page(PEER, 3, "stale"), None)
        .unwrap();
    assert_eq!(home.drafts.text(PEER), "local");
    assert_eq!(home.drafts.text(-PEER), "group");
    assert!(!home.drafts.dirty(PEER));
    assert!(home.drafts.apply(UID, page(PEER, 3, ""), None).is_err());
}

#[test]
fn no_blank_writes_and_no_stale_clear_over_a_new_remote_draft() {
    let mut home = Home::new(UID);
    home.edit_draft(PEER, "");
    assert!(home.drafts.patch(UID, PEER).is_none());
    home.drafts.apply(UID, page(PEER, 2, "old"), None).unwrap();
    home.edit_draft(PEER, "");
    let mut conflict = page(PEER, 3, "new");
    conflict.conflict = true;
    home.drafts.apply(UID, conflict, Some(PEER)).unwrap();
    assert_eq!(home.drafts.text(PEER), "new");
    assert!(!home.drafts.dirty(PEER));
    home.edit_draft(PEER, "still typing");
    home.drafts
        .apply(UID, page(PEER, 4, "remote"), None)
        .unwrap();
    assert_eq!(home.drafts.text(PEER), "still typing");
    home.edit_draft(PEER, "");
    assert_eq!(home.drafts.text(PEER), "remote");
    assert!(!home.drafts.dirty(PEER));
}

#[test]
fn terminal_rendering_cannot_execute_draft_controls_or_truncate_long_unicode() {
    let text = format!("\x1b[31m\t\n{}", "🌊".repeat(3000));
    let mut edit = Editor::with_limit(&text, MAX_DRAFT_BYTES);
    edit.insert("好");
    assert!(edit.text.ends_with('好'));
    assert!(!display_input(&edit.text).chars().any(char::is_control));
    assert!(edit.text.starts_with('\x1b'));
    let mut home = Home::new(UID);
    home.edit_draft(PEER, &edit.text);
    home.edit_draft(PEER, &"🌊".repeat(4097));
    assert_eq!(home.drafts.text(PEER), edit.text);
}

#[tokio::test]
async fn group_edit_conflict_and_send_use_text_only_patches_on_the_authenticated_stream() {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let mut vault = Vault::at(&dir, "127.0.0.1:7444".parse().unwrap(), b"ca").unwrap();
    let (stream, mut server) = tokio::io::duplex(4096);
    let (core, ()) = tokio::join!(
        AsyncClient::open_test_stream(stream, vault.device.as_bytes(), crate::PLATFORM),
        crate::connection_tests::handshake(&mut server, false)
    );
    let mut core = core.unwrap();
    let mut client = Client::new(&mut core);
    client.watching = true;
    let mut home = Home::new(UID);
    home.groups.push(rl::Group {
        group_id: 23,
        ..Default::default()
    });
    home.direct.peer = -23;
    let sender = async {
        home.pull_drafts(&mut client, &mut vault).await.unwrap();
        assert_eq!(home.drafts.text(-23), "remote");
        home.edit_draft(-23, "new");
        home.save_draft(&mut client, &mut vault, -23).await.unwrap();
        assert!(!home.drafts.dirty(-23));
        home.send(&mut client, &mut vault, "new").await.unwrap();
        assert_eq!(home.drafts.text(-23), "");
        assert!(!home.drafts.dirty(-23));
    };
    let peer = async {
        for index in 0..6 {
            let frame = ripple_wire::read_frame(&mut server).await.unwrap().unwrap();
            let Packet::Request(req) = frame.packet else {
                panic!("expected a request")
            };
            let payload = match (index, req) {
                (0, Request::SyncDialogs(q)) => {
                    assert_eq!(q, rl::SyncDialogsRequest::default());
                    Response::SyncDialogs(page(-23, 9, "remote"))
                }
                (1 | 2 | 4, Request::SyncDialogs(q)) => {
                    let (revision, text) = match index {
                        1 => (9, "new"),
                        2 => (10, "new"),
                        _ => (11, ""),
                    };
                    assert_eq!(
                        q.patch.unwrap(),
                        rl::DialogPatch {
                            conversation_id: 23,
                            expected_revision: revision,
                            draft: Some(text.into()),
                            ..Default::default()
                        }
                    );
                    let mut result =
                        page(-23, revision + 1, if index == 1 { "other" } else { text });
                    result.conflict = index == 1;
                    Response::SyncDialogs(result)
                }
                (3, Request::SendMessage(q)) => {
                    assert_eq!(q.conversation_id, 23);
                    assert!(!q.allow_pending);
                    Response::SendMessage(rl::SendMessageResponse {
                        client_message_id: q.client_message_id,
                        state: rl::SendState::Sent as i32,
                        created_at: 100,
                        key: Some(rl::MessageKey {
                            conversation_id: 23,
                            message_id: 1,
                        }),
                        ..Default::default()
                    })
                }
                (5, Request::GetHistory(q)) => {
                    assert_eq!(q.conversation_id, 23);
                    Response::GetHistory(Default::default())
                }
                _ => panic!("unexpected RPC"),
            };
            write_frame(
                &mut server,
                &rl::Frame {
                    packet: Packet::Response(payload),
                    ..frame
                },
            )
            .await
            .unwrap();
        }
    };
    tokio::join!(sender, peer);
    drop(vault);
    for file in std::fs::read_dir(&dir).unwrap() {
        std::fs::remove_file(file.unwrap().path()).unwrap();
    }
    std::fs::remove_dir(&dir).unwrap();
}
