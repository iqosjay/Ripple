use super::*;
use ripple_wire::{
    pb::{request::Payload as Request, ErrorCode},
    MAX_FRAME_BYTES,
};

fn hello() -> pb::HelloRequest {
    let mut id = vec![0; 16];
    id[6] = 0x40;
    id[8] = 0x80;
    pb::HelloRequest {
        supported_versions: vec![VERSION + 1, VERSION],
        device: Some(pb::Device {
            device_id: id,
            platform: pb::Platform::WindowsCli as i32,
        }),
        client_version: "1.0".into(),
        supports_message_events: true,
    }
}

fn request(id: u64, method: i32, payload: Option<Request>) -> pb::Frame {
    pb::Frame {
        version: VERSION,
        request_id: id,
        r#type: PacketType::Request as i32,
        method,
        packet: Some(Packet::Request(pb::Request { payload })),
    }
}

fn negotiate(state: &mut RequestContext, hello: pb::HelloRequest) -> Reply {
    Gateway::default()
        .dispatch(
            state,
            request(3, pb::Method::Hello as i32, Some(Request::Hello(hello))),
        )
        .unwrap()
}

fn payload(reply: Reply) -> Response {
    match reply.frame.packet.unwrap() {
        Packet::Response(response) => response.payload.unwrap(),
        _ => panic!("Expected an RPC response"),
    }
}

fn expect_error(reply: Reply, code: ErrorCode, close: bool) {
    assert_eq!(reply.close, close);
    match payload(reply) {
        Response::Error(error) => assert_eq!(error.code, code as i32),
        _ => panic!("Expected an RPC error"),
    }
}

#[test]
fn hello_negotiates_v1_and_ping_preserves_the_request_id() {
    let mut state = RequestContext::default();
    let first = negotiate(&mut state, hello());
    assert!(!first.close);
    assert_eq!(first.frame.request_id, 3);
    match payload(first) {
        Response::Hello(result) => {
            assert_eq!(result.selected_version, VERSION);
            assert_eq!(result.max_frame_bytes, MAX_FRAME_BYTES as u32);
            assert_eq!(result.heartbeat_interval_ms, 30_000);
            assert!(!result.supports_message_events);
            assert!(!result.supports_profiles);
        }
        _ => panic!("Expected Hello"),
    }
    let ping = pb::Frame {
        version: VERSION,
        request_id: 1,
        r#type: PacketType::Ping as i32,
        method: 0,
        packet: Some(Packet::Ping(pb::Ping {})),
    };
    let gateway = Gateway::default();
    let reply = gateway.dispatch(&mut state, ping.clone()).unwrap();
    assert_eq!(reply.frame.request_id, 1);
    assert!(matches!(reply.frame.packet, Some(Packet::Pong(_))));
    assert!(gateway.dispatch(&mut state, ping).is_err());
}

#[test]
fn bad_hello_closes_connection() {
    let mut invalid = hello();
    invalid.supported_versions = vec![VERSION + 1];
    expect_error(
        negotiate(&mut RequestContext::default(), invalid),
        ErrorCode::UnsupportedVersion,
        true,
    );
    let wrong_id = pb::Device {
        platform: pb::Platform::Android as i32,
        device_id: vec![0; 16],
    };
    for bad_device in [None, Some(pb::Device::default()), Some(wrong_id)] {
        let mut invalid = hello();
        invalid.device = bad_device;
        expect_error(
            negotiate(&mut RequestContext::default(), invalid),
            ErrorCode::InvalidArgument,
            true,
        );
    }
}

#[test]
fn android_hello_requires_the_supported_frame_version() {
    let mut android = hello();
    android.device.as_mut().unwrap().platform = pb::Platform::Android as i32;
    let mut mismatch = request(
        1,
        pb::Method::Hello as i32,
        Some(Request::Hello(android.clone())),
    );
    mismatch.version = VERSION + 1;
    let failed = Gateway::default()
        .dispatch(&mut RequestContext::default(), mismatch)
        .unwrap();
    expect_error(failed, ErrorCode::UnsupportedVersion, true);
    let accepted = negotiate(&mut RequestContext::default(), android);
    assert!(matches!(payload(accepted), Response::Hello(_)));
}

#[test]
fn hello_is_required_once_and_grants_no_business_access() {
    let gateway = Gateway::default();
    let mut state = RequestContext::default();
    let profile = request(
        1,
        pb::Method::GetProfile as i32,
        Some(Request::GetProfile(pb::GetProfileRequest {})),
    );
    expect_error(
        gateway.dispatch(&mut state, profile.clone()).unwrap(),
        ErrorCode::Protocol,
        true,
    );

    let mut state = RequestContext::default();
    negotiate(&mut state, hello());
    expect_error(
        gateway.dispatch(&mut state, profile).unwrap(),
        ErrorCode::UnsupportedMethod,
        false,
    );
    let unknown = gateway.dispatch(&mut state, request(4, 999, None)).unwrap();
    assert_eq!(unknown.frame.method, 999);
    expect_error(unknown, ErrorCode::UnsupportedMethod, false);
    let repeated = request(5, pb::Method::Hello as i32, Some(Request::Hello(hello())));
    expect_error(
        gateway.dispatch(&mut state, repeated).unwrap(),
        ErrorCode::Protocol,
        true,
    );
}

#[test]
fn push_requires_an_explicitly_supported_client_version() {
    let gateway = Gateway::new(Some(crate::demo::server()));
    for version in ["0.1.0", "0.1.1", "0.1.2", "0.1.10", "unknown"] {
        let mut state = RequestContext::default();
        let mut hello = hello();
        hello.client_version = version.into();
        let frame = request(3, pb::Method::Hello as i32, Some(Request::Hello(hello)));
        let reply = gateway.dispatch(&mut state, frame).unwrap();
        assert!(!reply.close);
        let Response::Hello(result) = payload(reply) else {
            panic!("Expected Hello");
        };
        assert!(result.supports_message_events);
        assert!(result.supports_profiles);
        assert_eq!(
            state.client.unwrap().push_enabled(),
            matches!(version, "0.1.1" | "0.1.2")
        );
    }
}

#[test]
fn chat_rejects_clients_without_event_support_before_login() {
    let mut hello = hello();
    hello.supports_message_events = false;
    hello.client_version = "0.1.2".into();
    let frame = request(3, pb::Method::Hello as i32, Some(Request::Hello(hello)));
    let gateway = Gateway::new(Some(crate::demo::server()));
    let mut state = RequestContext::default();
    expect_error(
        gateway.dispatch(&mut state, frame).unwrap(),
        ErrorCode::UnsupportedVersion,
        true,
    );
    assert!(!state.negotiated && state.client.is_none());
}
