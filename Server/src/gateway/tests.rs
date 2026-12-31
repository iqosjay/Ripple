use super::*;
use ripple_wire::{
    rl::{request::Payload as Request, ErrorCode},
    LAYER, MAX_FRAME_BYTES,
};

fn hello() -> rl::HelloRequest {
    let mut id = vec![0; 16];
    id[6] = 0x40;
    id[8] = 0x80;
    rl::HelloRequest {
        device: Some(rl::Device {
            device_id: id,
            platform: rl::Platform::WindowsCli as i32,
        }),
        client_version: "1.0".into(),
        supports_message_events: true,
    }
}

fn invoke(id: u64, layer: u32, query: rl::HelloRequest) -> rl::Frame {
    rl::Frame {
        request_id: id,
        packet: Packet::InvokeWithLayer(rl::RlInvokeWithLayer { layer, query }),
    }
}

fn negotiate(state: &mut RequestContext, hello: rl::HelloRequest) -> Reply {
    Gateway::default()
        .dispatch(state, invoke(3, LAYER, hello))
        .unwrap()
}

fn payload(reply: Reply) -> Response {
    match reply.frame.packet {
        Packet::Response(response) => response,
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
fn hello_negotiates_latest_and_ping_preserves_the_request_id() {
    let mut state = RequestContext::default();
    let first = negotiate(&mut state, hello());
    assert!(!first.close);
    assert_eq!(first.frame.request_id, 3);
    match payload(first) {
        Response::Hello(result) => {
            assert_eq!(result.layer, LAYER);
            assert_eq!(result.max_frame_bytes, MAX_FRAME_BYTES as u32);
            assert_eq!(result.heartbeat_interval_ms, 30_000);
            assert!(!result.supports_message_events);
            assert!(!result.supports_profiles);
        }
        _ => panic!("Expected Hello"),
    }
    let ping = rl::Frame {
        request_id: 1,
        packet: Packet::Ping(rl::Ping {}),
    };
    let gateway = Gateway::default();
    let reply = gateway.dispatch(&mut state, ping.clone()).unwrap();
    assert_eq!(reply.frame.request_id, 1);
    assert!(matches!(reply.frame.packet, Packet::Pong(_)));
    assert!(gateway.dispatch(&mut state, ping).is_err());
}

#[test]
fn bad_hello_closes_connection() {
    for layer in [0, LAYER + 1] {
        let bad = Gateway::default()
            .dispatch(&mut RequestContext::default(), invoke(1, layer, hello()))
            .unwrap();
        expect_error(bad, ErrorCode::UnsupportedVersion, true);
    }
    let wrong_id = rl::Device {
        platform: rl::Platform::Android as i32,
        device_id: vec![0; 16],
    };
    for bad_device in [None, Some(rl::Device::default()), Some(wrong_id)] {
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
fn layer_is_bound_to_one_connection_and_cannot_change_midstream() {
    let mut a = RequestContext::default();
    let mut b = RequestContext::default();
    let mut android = hello();
    android.device.as_mut().unwrap().platform = rl::Platform::Android as i32;
    let gateway = Gateway::default();
    let first = gateway.dispatch(&mut a, invoke(1, 1, android)).unwrap();
    assert!(matches!(
        payload(first),
        Response::Hello(rl::HelloResponse { layer: 1, .. })
    ));
    negotiate(&mut b, hello());
    assert_eq!(LAYER, 1);
    assert_eq!((a.layer(), b.layer()), (1, LAYER));
    expect_error(
        gateway
            .dispatch(&mut a, invoke(2, LAYER + 1, hello()))
            .unwrap(),
        ErrorCode::Protocol,
        true,
    );
    assert_eq!(a.layer(), 1);
}

#[test]
fn hello_is_required_once_and_grants_no_business_access() {
    let gateway = Gateway::default();
    let mut state = RequestContext::default();
    let profile = rl::Frame {
        request_id: 1,
        packet: Packet::Request(Request::GetProfile(rl::GetProfileRequest {})),
    };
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
    let repeated = rl::Frame {
        request_id: 5,
        packet: Packet::Request(Request::Hello(hello())),
    };
    expect_error(
        gateway.dispatch(&mut state, repeated).unwrap(),
        ErrorCode::Protocol,
        true,
    );
}

#[test]
fn password_reset_requires_hello_and_the_email_service() {
    let gateway = Gateway::default();
    for request in [
        Request::PasswordResetCode(Default::default()),
        Request::ResetPassword(Default::default()),
    ] {
        let frame = rl::Frame {
            request_id: 2,
            packet: Packet::Request(request),
        };
        expect_error(
            gateway
                .dispatch(&mut RequestContext::default(), frame.clone())
                .unwrap(),
            ErrorCode::Protocol,
            true,
        );
        let mut state = RequestContext::default();
        let reply = gateway.dispatch(&mut state, invoke(1, 1, hello())).unwrap();
        assert!(matches!(payload(reply), Response::Hello(_)));
        expect_error(
            gateway.dispatch(&mut state, frame).unwrap(),
            ErrorCode::UnsupportedMethod,
            false,
        );
    }
}

#[test]
fn hello_accepts_only_assigned_platform_ids() {
    for (platform, id) in [
        (rl::Platform::Android, 1),
        (rl::Platform::WindowsCli, 2),
        (rl::Platform::WindowsDesktop, 3),
        (rl::Platform::LinuxCli, 4),
        (rl::Platform::LinuxDesktop, 5),
        (rl::Platform::Web, 6),
    ] {
        assert_eq!(platform as i32, id);
        let mut request = hello();
        request.device.as_mut().unwrap().platform = id;
        let reply = negotiate(&mut RequestContext::default(), request);
        assert!(matches!(payload(reply), Response::Hello(_)));
    }
    for id in [-1, 0, 7] {
        let mut request = hello();
        request.device.as_mut().unwrap().platform = id;
        expect_error(
            negotiate(&mut RequestContext::default(), request),
            ErrorCode::InvalidArgument,
            true,
        );
    }
}
