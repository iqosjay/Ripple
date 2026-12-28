use pb::{frame::Packet, response::Payload, PacketType};
use ripple_client_core::AsyncClient;
use ripple_wire::{pb, read_frame, write_frame, MAX_FRAME_BYTES, VERSION};
use tokio::io::duplex;
use uuid::Uuid;

pub(crate) async fn handshake(server: &mut tokio::io::DuplexStream, wrong_id: bool) {
    let frame = read_frame(server).await.unwrap().unwrap();
    assert_eq!(frame.method, pb::Method::Hello as i32);
    let Some(Packet::Request(pb::Request {
        payload: Some(pb::request::Payload::Hello(hello)),
    })) = frame.packet
    else {
        panic!("expected Hello");
    };
    let device = hello.device.unwrap();
    assert_eq!(hello.client_version, "0.1.1");
    assert!(hello.supports_message_events);
    assert_eq!(device.platform(), pb::Platform::WindowsCli);
    assert_eq!(
        Uuid::from_slice(&device.device_id)
            .unwrap()
            .get_version_num(),
        4
    );
    write_frame(
        server,
        &pb::Frame {
            version: VERSION,
            request_id: frame.request_id,
            r#type: PacketType::Response as i32,
            method: pb::Method::Hello as i32,
            packet: Some(Packet::Response(pb::Response {
                payload: Some(Payload::Hello(pb::HelloResponse {
                    selected_version: VERSION,
                    server_time: 1,
                    max_frame_bytes: MAX_FRAME_BYTES as u32,
                    heartbeat_interval_ms: 30_000,
                    ..Default::default()
                })),
            })),
        },
    )
    .await
    .unwrap();
    let ping = read_frame(server).await.unwrap().unwrap();
    assert!(matches!(ping.packet, Some(Packet::Ping(_))));
    write_frame(
        server,
        &pb::Frame {
            version: VERSION,
            request_id: if wrong_id {
                frame.request_id
            } else {
                ping.request_id
            },
            r#type: PacketType::Pong as i32,
            method: 0,
            packet: Some(Packet::Pong(pb::Pong { server_time: 2 })),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn negotiates_cli_identity_and_correlates_pong() {
    for wrong_id in [false, true] {
        let (stream, mut server) = duplex(4096);
        let device = Uuid::new_v4();
        let (result, ()) = tokio::join!(
            AsyncClient::open_test_stream(stream, device.as_bytes(), pb::Platform::WindowsCli),
            handshake(&mut server, wrong_id)
        );
        if wrong_id {
            assert!(matches!(result, Err(ripple_client_core::Status::Protocol)));
        } else {
            assert_eq!(result.unwrap().hello().selected_version, VERSION);
        }
    }
}

#[tokio::test]
async fn partial_event_survives_input_and_pong_does_not_consume_changes() {
    use pb::event::Payload as Event;
    use ripple_client_core::operation;
    use tokio::io::AsyncWriteExt;

    let (stream, mut server) = duplex(4096);
    let device = operation();
    let (client, ()) = tokio::join!(
        AsyncClient::open_test_stream(stream, &device, pb::Platform::WindowsCli),
        handshake(&mut server, false)
    );
    let mut client = client.unwrap();
    let resume = async {
        let frame = read_frame(&mut server).await.unwrap().unwrap();
        assert_eq!(frame.method(), pb::Method::ResumeSession);
        let reply = pb::ResumeSessionResponse {
            session_id: operation(),
            account: Some(pb::Account {
                profile: Some(pb::User {
                    user_id: 10001,
                    ..Default::default()
                }),
                email: "cli@example.test".into(),
            }),
        };
        write_frame(
            &mut server,
            &pb::Frame {
                r#type: PacketType::Response as i32,
                packet: Some(Packet::Response(pb::Response {
                    payload: Some(Payload::ResumeSession(reply)),
                })),
                ..frame
            },
        )
        .await
        .unwrap();
    };
    let (resumed, ()) = tokio::join!(client.resume(&[1; 32]), resume);
    resumed.unwrap();
    let notice = |event| pb::Frame {
        version: VERSION,
        r#type: PacketType::Event as i32,
        packet: Some(Packet::Event(pb::Event {
            payload: Some(event),
        })),
        ..Default::default()
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &notice(Event::InboxChanged(Default::default())))
        .await
        .unwrap();
    for cut in [2, bytes.len() - 1] {
        server.write_all(&bytes[..cut]).await.unwrap();
        tokio::select! {
            biased;
            _ = client.receive_event() => panic!("incomplete frame"),
            _ = std::future::ready(()) => {}
        }
        let respond = async {
            let ping = read_frame(&mut server).await.unwrap().unwrap();
            assert!(matches!(ping.packet, Some(Packet::Ping(_))));
            server.write_all(&bytes[cut..]).await.unwrap();
            write_frame(
                &mut server,
                &notice(Event::GroupListChanged(Default::default())),
            )
            .await
            .unwrap();
            write_frame(
                &mut server,
                &pb::Frame {
                    r#type: PacketType::Pong as i32,
                    packet: Some(Packet::Pong(pb::Pong { server_time: 2 })),
                    ..ping
                },
            )
            .await
            .unwrap();
        };
        let (pong, ()) = tokio::join!(client.ping(), respond);
        pong.unwrap();
        assert!(client.take_inbox_change());
        assert!(client.take_group_change());
        assert!(!client.take_inbox_change() && !client.take_group_change());
    }
}
