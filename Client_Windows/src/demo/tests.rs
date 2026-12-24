use super::*;
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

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
    }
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
