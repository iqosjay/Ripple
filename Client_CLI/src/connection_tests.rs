use ripple_client_core::AsyncClient;
use ripple_wire::{read_frame, rl, write_frame, LAYER, MAX_FRAME_BYTES};
use rl::{frame::Packet, response::Payload};
use tokio::io::duplex;
use uuid::Uuid;

pub(crate) async fn handshake(server: &mut tokio::io::DuplexStream, wrong_id: bool) {
    let frame = read_frame(server).await.unwrap().unwrap();
    let Packet::InvokeWithLayer(rl::RlInvokeWithLayer {
        layer: LAYER,
        query: hello,
    }) = frame.packet
    else {
        panic!("expected Hello");
    };
    let device = hello.device.unwrap();
    assert_eq!(hello.client_version, "0.1.1");
    assert!(hello.supports_message_events);
    #[cfg(windows)]
    assert_eq!(device.platform(), rl::Platform::WindowsCli);
    #[cfg(target_os = "linux")]
    assert_eq!(device.platform(), rl::Platform::LinuxCli);
    assert_eq!(
        Uuid::from_slice(&device.device_id)
            .unwrap()
            .get_version_num(),
        4
    );
    write_frame(
        server,
        &rl::Frame {
            request_id: frame.request_id,
            packet: Packet::Response(Payload::Hello(rl::HelloResponse {
                layer: LAYER,
                server_time: 1,
                max_frame_bytes: MAX_FRAME_BYTES as u32,
                heartbeat_interval_ms: 30_000,
                ..Default::default()
            })),
        },
    )
    .await
    .unwrap();
    let ping = read_frame(server).await.unwrap().unwrap();
    assert!(matches!(ping.packet, Packet::Ping(_)));
    write_frame(
        server,
        &rl::Frame {
            request_id: if wrong_id {
                frame.request_id
            } else {
                ping.request_id
            },
            packet: Packet::Pong(rl::Pong { server_time: 2 }),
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
            AsyncClient::open_test_stream(stream, device.as_bytes(), crate::PLATFORM),
            handshake(&mut server, wrong_id)
        );
        if wrong_id {
            assert!(matches!(result, Err(ripple_client_core::Status::Protocol)));
        } else {
            assert_eq!(result.unwrap().hello().layer, LAYER);
        }
    }
}

#[tokio::test]
async fn partial_event_survives_input_and_pong_does_not_consume_changes() {
    use ripple_client_core::operation;
    use rl::event::Payload as Event;
    use tokio::io::AsyncWriteExt;

    let (stream, mut server) = duplex(4096);
    let device = operation();
    let (client, ()) = tokio::join!(
        AsyncClient::open_test_stream(stream, &device, crate::PLATFORM),
        handshake(&mut server, false)
    );
    let mut client = client.unwrap();
    let resume = async {
        let frame = read_frame(&mut server).await.unwrap().unwrap();
        assert!(matches!(
            frame.packet,
            Packet::Request(rl::Request::ResumeSession(_))
        ));
        let reply = rl::ResumeSessionResponse {
            session_id: operation(),
            account: Some(rl::Account {
                profile: Some(rl::User {
                    user_id: 10001,
                    ..Default::default()
                }),
                email: "cli@example.test".into(),
            }),
        };
        write_frame(
            &mut server,
            &rl::Frame {
                packet: Packet::Response(Payload::ResumeSession(reply)),
                ..frame
            },
        )
        .await
        .unwrap();
        let frame = read_frame(&mut server).await.unwrap().unwrap();
        assert!(matches!(
            frame.packet,
            Packet::Request(rl::Request::PublishDeviceKey(ref key)) if key.public_key.len() == 32
        ));
        write_frame(
            &mut server,
            &rl::Frame {
                packet: Packet::Response(Payload::PublishDeviceKey(
                    rl::PublishDeviceKeyResponse {},
                )),
                ..frame
            },
        )
        .await
        .unwrap();
    };
    client.set_device_secret(&[2; 32]).unwrap();
    let (resumed, ()) = tokio::join!(client.resume(&[1; 32]), resume);
    resumed.unwrap();
    let notice = |event| rl::Frame {
        packet: Packet::Event(event),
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
            assert!(matches!(ping.packet, Packet::Ping(_)));
            server.write_all(&bytes[cut..]).await.unwrap();
            write_frame(
                &mut server,
                &notice(Event::GroupListChanged(Default::default())),
            )
            .await
            .unwrap();
            write_frame(
                &mut server,
                &rl::Frame {
                    packet: Packet::Pong(rl::Pong { server_time: 2 }),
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
    let logout = async {
        let frame = read_frame(&mut server).await.unwrap().unwrap();
        write_frame(
            &mut server,
            &notice(Event::ProfileChanged(rl::ProfileChanged {
                user_id: 10001,
                revision: 2,
            })),
        )
        .await
        .unwrap();
        write_frame(
            &mut server,
            &rl::Frame {
                packet: Packet::Response(Payload::Logout(rl::LogoutResponse {})),
                ..frame
            },
        )
        .await
        .unwrap();
    };
    let (closed, ()) = tokio::join!(client.logout(), logout);
    closed.unwrap();
    assert!(client.take_profile_changes().is_empty());
}
