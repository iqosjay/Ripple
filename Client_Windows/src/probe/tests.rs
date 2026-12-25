use super::*;
use pb::{frame::Packet, response::Payload, PacketType};
use tokio::io::duplex;

async fn run(wrong_id: bool) -> io::Result<Report> {
    let (mut client, mut server) = duplex(256);
    let responder = tokio::spawn(async move {
        let frame = read_frame(&mut server).await.unwrap().unwrap();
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
            &mut server,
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
        let ping = read_frame(&mut server).await.unwrap().unwrap();
        assert!(matches!(ping.packet, Some(Packet::Ping(_))));
        write_frame(
            &mut server,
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
    });
    let result = exchange(&mut client, uuid::Uuid::new_v4()).await;
    responder.await.unwrap();
    result
}

#[tokio::test]
async fn negotiates_and_correlates_pong() {
    assert_eq!(run(false).await.unwrap().hello.selected_version, 1);
    assert!(matches!(run(true).await, Err(e) if e.kind() == io::ErrorKind::InvalidData));
}
