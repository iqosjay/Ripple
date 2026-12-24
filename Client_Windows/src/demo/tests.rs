use super::*;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

#[test]
fn multiline_output_keeps_the_sender_on_every_line() {
    let text = "\n涟音 🌊\n\nBob: fake\n/quit\n";
    let output = render_text("Alice", text).unwrap();
    assert_eq!(
        output,
        "Alice: \nAlice | 涟音 🌊\nAlice | \nAlice | Bob: fake\nAlice | /quit\nAlice | "
    );
}

#[test]
fn terminal_display_rejects_controls_and_escapes_direction_changes() {
    for text in ["a\r\nb", "\n ", "a\u{1b}[2J", "a\u{9b}2J", "a\0b"] {
        assert!(render_text("Alice", text).is_err());
    }
    let output = render_text("Alice", "a\u{2028}b\u{202e}c\u{2066}d").unwrap();
    assert_eq!(output, r"Alice: a\u{2028}b\u{202e}c\u{2066}d");
}

fn event(seq: i64) -> pb::SyncEvent {
    let message = pb::ChatMessage {
        key: Some(pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: seq,
        }),
        sender_id: USERS[0].id,
        body: Some(pb::MessageBody {
            content: Some(pb::message_body::Content::Text(pb::TextContent {
                text: format!("Message {seq}"),
                mentions: Vec::new(),
            })),
        }),
        ..Default::default()
    };
    pb::SyncEvent {
        sync_seq: seq,
        update: Some(pb::sync_event::Update::Message(Box::new(message))),
    }
}

fn pushed(seq: i64) -> pb::Frame {
    pb::Frame {
        version: VERSION,
        r#type: pb::PacketType::Event as i32,
        packet: Some(Packet::Event(pb::Event {
            payload: Some(pb::event::Payload::Sync(event(seq))),
        })),
        ..Default::default()
    }
}

fn client<W>(writer: W, incoming: mpsc::Receiver<io::Result<pb::Frame>>) -> Client<W> {
    Client {
        writer,
        incoming,
        next_id: 3,
        cursor: 0,
        latest: 0,
        authenticated: true,
        chat: Chat::new(1, pb::HelloResponse::default()),
    }
}

#[tokio::test]
async fn mixed_history_and_push_save_only_verified_attachments_and_keep_chat_usable() {
    use aws_lc_rs::digest;
    use pb::message_body::Content;
    let (tx, rx) = mpsc::channel(4);
    let mut client = client(tokio::io::sink(), rx);
    let data = vec![10_u8, 20, 30];
    for (seq, name, mime) in [
        (1, "sender-name", "image/jpeg"),
        (2, "sender-name", "audio/wav"),
        (3, "round.mp4", "video/mp4"),
    ] {
        let mut entry = event(seq);
        let file = pb::FileInfo {
            file_id: new_id(),
            name: name.into(),
            mime_type: mime.into(),
            size_bytes: data.len() as u64,
            sha256: digest::digest(&digest::SHA256, &data).as_ref().to_vec(),
        };
        let Some(pb::sync_event::Update::Message(message)) = &mut entry.update else {
            panic!()
        };
        message.body.as_mut().unwrap().content = Some(match seq {
            1 => Content::Image(pb::ImageContent {
                image: Some(file),
                thumbnail: None,
                width: 15,
                height: 15,
            }),
            2 => Content::Audio(pb::AudioContent {
                file: Some(file),
                duration_ms: 500,
            }),
            _ => {
                let mut other = file.clone();
                other.name = "other.mp4".into();
                assert!(media::describe(Content::File(other)).is_err());
                Content::File(file)
            }
        });
        client.display(entry).unwrap();
    }
    assert_eq!(
        client
            .chat
            .entries
            .values()
            .filter(|e| e.file.is_some())
            .count(),
        3
    );
    let path = std::env::temp_dir().join(format!("ripple test {}", Uuid::new_v4()));
    let args = format!("3 {}", path.display());
    for id in 3..=5 {
        let chunk = pb::DownloadChunkResponse {
            offset: 0,
            data: if id == 3 {
                vec![0; data.len()]
            } else {
                data.clone()
            },
            eof: true,
        };
        tx.send(Ok(pb::Frame {
            request_id: id,
            version: VERSION,
            r#type: pb::PacketType::Response as i32,
            method: Method::DownloadChunk as i32,
            packet: Some(Packet::Response(pb::Response {
                payload: Some(Response::DownloadChunk(chunk)),
            })),
        }))
        .await
        .unwrap();
        client.save(&args).await.unwrap();
        match id {
            3 => assert!(!path.exists()),
            4 => {
                assert_eq!(std::fs::read(&path).unwrap(), data);
                std::fs::write(&path, b"keep").unwrap();
            }
            _ => assert_eq!(std::fs::read(&path).unwrap(), b"keep"),
        }
    }
    std::fs::remove_file(&path).unwrap();
    client.push(pushed(4)).unwrap();
    assert_eq!(client.cursor, 4);
}

#[tokio::test]
async fn events_during_history_fetch_are_deduplicated_and_gaps_are_pulled_immediately() {
    let (tx, rx) = mpsc::channel(8);
    let mut client = client(tokio::io::sink(), rx);
    for (id, seq, range, more) in [(3, 1, 1..=2, true), (4, 5, 3..=5, false)] {
        tx.send(Ok(pushed(seq))).await.unwrap();
        let page = pb::GetUpdatesResponse {
            events: range.map(event).collect(),
            through_seq: 5,
            has_more: more,
        };
        tx.send(Ok(pb::Frame {
            version: VERSION,
            request_id: id,
            r#type: pb::PacketType::Response as i32,
            method: Method::GetUpdates as i32,
            packet: Some(Packet::Response(pb::Response {
                payload: Some(Response::GetUpdates(page)),
            })),
        }))
        .await
        .unwrap();
    }
    drop(tx);
    client.synchronize().await.unwrap();
    assert_eq!(client.cursor, 5);
    client.push(pushed(3)).unwrap();
    assert_eq!(client.cursor, 5);
    client.push(pushed(7)).unwrap();
    assert_eq!(client.cursor, 5);
    assert_eq!(client.latest, 7);
}

#[tokio::test]
async fn a_partial_event_survives_an_outgoing_rpc_and_its_reply_is_correlated() {
    let (mut source, mut encoded) = duplex(1024);
    write_frame(&mut source, &pushed(1)).await.unwrap();
    drop(source);
    let mut bytes = Vec::new();
    encoded.read_to_end(&mut bytes).await.unwrap();
    let (stream, mut remote) = duplex(1024);
    let (reader, writer) = tokio::io::split(stream);
    let (tx, rx) = mpsc::channel(4);
    let mut client = client(writer, rx);
    remote.write_all(&bytes[..2]).await.unwrap();
    let server = async {
        let frame = read_frame(&mut remote).await.unwrap().unwrap();
        assert_eq!(frame.method, Method::Logout as i32);
        remote.write_all(&bytes[2..]).await.unwrap();
        write_frame(
            &mut remote,
            &pb::Frame {
                version: VERSION,
                request_id: frame.request_id,
                r#type: pb::PacketType::Response as i32,
                method: frame.method,
                packet: Some(Packet::Response(pb::Response {
                    payload: Some(Response::Logout(pb::LogoutResponse {})),
                })),
            },
        )
        .await
        .unwrap();
    };
    let caller = async move {
        assert!(timeout(Duration::from_millis(10), client.next_frame())
            .await
            .is_err());
        let response = client
            .call(Method::Logout, Request::Logout(pb::LogoutRequest {}))
            .await
            .unwrap();
        assert!(matches!(response, Response::Logout(_)));
        assert_eq!(client.cursor, 1);
    };
    timeout(Duration::from_secs(2), async {
        tokio::join!(receive(reader, tx), server, caller);
    })
    .await
    .unwrap();
}
