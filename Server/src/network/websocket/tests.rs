use super::*;
use crate::{gateway::Gateway, network::connection};
use ripple_wire::{
    read_frame,
    rl::{FramePacket as Packet, Platform},
    write_frame, LAYER,
};
use tokio::{
    io::{duplex, AsyncWriteExt, DuplexStream},
    sync::watch,
    task::JoinHandle,
    time::Instant,
};
use tokio_tungstenite::{client_async, tungstenite::client::IntoClientRequest};

const SITE: &str = "https://web.test:4521";
const LOCAL: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

fn client_request() -> Request {
    let mut request = format!("wss://web.test:4521{PATH}")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", HeaderValue::from_static(SITE));
    request
        .headers_mut()
        .insert("sec-websocket-protocol", HeaderValue::from_static(PROTOCOL));
    request
}

fn request() -> Request {
    let mut parsed = client_request();
    *parsed.uri_mut() = PATH.parse().unwrap();
    parsed
}

fn origin() -> Origin {
    Origin::parse(SITE.to_owned()).unwrap()
}

#[test]
fn only_exact_https_origins_and_unambiguous_upgrades_are_accepted() {
    for bad in [
        "",
        "http://web.test",
        "https://*",
        "https://web.test/",
        "https://web.test?x",
        "https://u@web.test",
        "https://web.test:0",
        "https://web.test:65536",
        "https://web.test:bad",
    ] {
        assert!(Origin::parse(bad.into()).is_err(), "{bad}");
    }
    assert!(Origin::parse("https://web.test".into()).is_ok());
    assert!(Origin::parse("https://[::1]:4521".into()).is_ok());
    let origin = origin();
    assert_eq!(origin.peer(&request(), LOCAL), Some(LOCAL));
    for key in ["origin", "host", "sec-websocket-protocol"] {
        let mut req = request();
        let value = req.headers_mut().remove(key).unwrap();
        assert!(origin.peer(&req, LOCAL).is_none());
        req.headers_mut()
            .insert(key, HeaderValue::from_static("wrong"));
        assert!(origin.peer(&req, LOCAL).is_none());
        req.headers_mut().insert(key, value.clone());
        req.headers_mut().append(key, value);
        assert!(origin.peer(&req, LOCAL).is_none());
    }
    let mut req = request();
    *req.uri_mut() = format!("{PATH}?x=1").parse().unwrap();
    assert!(origin.peer(&req, LOCAL).is_none());
}

#[test]
fn only_loopback_can_upgrade_and_assert_one_forwarded_address() {
    let mut req = request();
    let direct = [192, 0, 2, 15].into();
    assert_eq!(origin().peer(&req, direct), None);
    req.headers_mut()
        .insert("x-real-ip", HeaderValue::from_static("192.0.2.16"));
    assert_eq!(origin().peer(&req, direct), None);
    assert_eq!(origin().peer(&req, LOCAL), Some([192, 0, 2, 16].into()));
    req.headers_mut()
        .append("x-real-ip", HeaderValue::from_static("192.0.2.17"));
    assert!(origin().peer(&req, LOCAL).is_none());
}

fn start(site: Option<Origin>, peer: IpAddr) -> (DuplexStream, JoinHandle<io::Result<()>>) {
    let (client, mut server) = duplex(2 * MAX_FRAME_BYTES);
    let task = tokio::spawn(async move {
        let (_stop, mut receiver) = watch::channel(());
        connection::route(
            &mut server,
            &mut receiver,
            Instant::now() + Duration::from_secs(3),
            Gateway::default(),
            peer,
            site,
        )
        .await
    });
    (client, task)
}

fn hello(platform: Platform) -> Frame {
    Frame {
        request_id: 1,
        packet: Packet::InvokeWithLayer(rl::RlInvokeWithLayer {
            layer: LAYER,
            query: rl::HelloRequest {
                device: Some(rl::Device {
                    device_id: uuid::Uuid::new_v4().into_bytes().to_vec(),
                    platform: platform as i32,
                }),
                client_version: "test".into(),
                supports_message_events: false,
            },
        }),
    }
}

fn binary(frame: &Frame) -> Message {
    Message::Binary(Bytes::from(codec::encode(frame).unwrap()).slice(codec::PREFIX_BYTES..))
}

async fn connect() -> (WebSocketStream<DuplexStream>, JoinHandle<io::Result<()>>) {
    let (client, task) = start(Some(origin()), LOCAL);
    let (ws, response) = client_async(client_request(), client).await.unwrap();
    assert_eq!(response.headers()["sec-websocket-protocol"], PROTOCOL);
    (ws, task)
}

#[tokio::test]
async fn direct_tcp_peers_and_disabled_upgrades_cannot_open_websockets() {
    let direct = [192, 0, 2, 15].into();
    for (site, peer) in [(None, LOCAL), (Some(origin()), direct)] {
        let (client, task) = start(site, peer);
        let mut req = client_request();
        req.headers_mut()
            .insert("x-real-ip", HeaderValue::from_static("127.0.0.1"));
        let result = client_async(req, client).await;
        assert!(result.is_err());
        assert!(task.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn native_negotiation_survives_protocol_detection() {
    for site in [None, Some(origin())] {
        let (mut client, task) = start(site, [192, 0, 2, 15].into());
        write_frame(&mut client, &hello(Platform::WindowsCli))
            .await
            .unwrap();
        let response = read_frame(&mut client).await.unwrap().unwrap();
        assert!(matches!(
            response.packet,
            Packet::Response(rl::Response::Hello(_))
        ));
        client.shutdown().await.unwrap();
        task.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn web_negotiation_control_ping_and_rl_ping_share_one_connection() {
    let (mut ws, task) = connect().await;
    ws.send(binary(&hello(Platform::Web))).await.unwrap();
    let next = ws.next().await.unwrap().unwrap();
    assert!(next.is_binary());
    let frame = codec::decode_body(&next.into_data()).unwrap();
    assert!(matches!(
        frame.packet,
        Packet::Response(rl::Response::Hello(_))
    ));
    ws.send(Message::Ping(Bytes::new())).await.unwrap();
    assert_eq!(
        ws.next().await.unwrap().unwrap(),
        Message::Pong(Bytes::new())
    );
    ws.send(binary(&Frame {
        request_id: 2,
        packet: Packet::Ping(rl::Ping {}),
    }))
    .await
    .unwrap();
    let pong = codec::decode_body(&ws.next().await.unwrap().unwrap().into_data()).unwrap();
    assert_eq!(pong.request_id, 2);
    assert!(matches!(pong.packet, Packet::Pong(_)));
    ws.close(None).await.unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn rejects_non_web_non_binary_prefixed_trailing_and_oversize_records() {
    let encoded = codec::encode(&hello(Platform::Web)).unwrap();
    for bad in [
        binary(&hello(Platform::WindowsCli)),
        Message::Text("invalid".into()),
        Message::Binary(encoded.clone().into()),
        Message::Binary(encoded[codec::PREFIX_BYTES..].repeat(2).into()),
        Message::Binary(vec![0; MAX_FRAME_BYTES + 1].into()),
    ] {
        let (mut ws, task) = connect().await;
        ws.send(bad).await.unwrap();
        assert!(task.await.unwrap().is_err());
    }
}
