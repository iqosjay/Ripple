use super::*;
use std::sync::Barrier;
use std::thread;

#[tokio::test]
async fn concurrent_retries_share_one_message_and_one_event() {
    let server = crate::demo::server();
    let mut peer = push_client(&server, 1);
    let (mut mobile, _) = android_login(&server, Uuid::new_v4());
    let mut desktop = logged_in(server, 0);
    let request = text_request();
    let barrier = Barrier::new(2);
    let (left, right) = thread::scope(|scope| {
        let left = scope.spawn(|| {
            barrier.wait();
            mobile.request(request.clone())
        });
        barrier.wait();
        let right = desktop.request(request.clone());
        (left.join().unwrap().unwrap(), right.unwrap())
    });
    assert_eq!(left, right);
    let pushed = tokio::time::timeout(Duration::from_secs(1), peer.next_event())
        .await
        .unwrap()
        .unwrap();
    let Response::GetUpdates(page) = peer
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected updates");
    };
    assert_eq!(page.events, vec![pushed]);
    let Request::SendMessage(mut conflict) = request else {
        unreachable!()
    };
    conflict.body.as_mut().unwrap().content =
        Some(pb::message_body::Content::Text(pb::TextContent {
            text: "Changed".into(),
            mentions: vec![],
        }));
    assert_eq!(
        mobile.request(Request::SendMessage(conflict)),
        Err(ErrorCode::IdempotencyMismatch)
    );
    expect_no_event(&mut peer).await;
}

#[tokio::test]
async fn disconnected_route_rejoins_at_the_history_boundary() {
    let server = crate::demo::server();
    let mut peer = logged_in(server.clone(), 1);
    let device = Uuid::new_v4();
    let (_, credentials) = android_login(&server, device);
    let connect = || {
        let mut client = android(&server, device);
        client.push_enabled = true;
        client.request(resume(&credentials)).unwrap();
        client
    };
    let original = connect();
    peer.request(text_request()).unwrap();
    drop(original);
    peer.request(text_request()).unwrap();
    let mut resumed = connect();
    expect_no_event(&mut resumed).await;
    let Response::GetUpdates(page) = resumed
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected updates");
    };
    assert_eq!(page.through_seq, 2);
    assert_eq!(page.events.len(), 2);
    peer.request(text_request()).unwrap();
    let next = tokio::time::timeout(Duration::from_secs(1), resumed.next_event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.sync_seq, 3);
}

#[test]
fn account_access_and_routing_use_configured_user_ids() {
    let accounts = [42, 7].map(|user_id| pb::Account {
        email: format!("user{user_id}@example.test"),
        profile: Some(pb::User {
            user_id,
            ..Default::default()
        }),
    });
    let services = Services::private_chat(accounts, 4096, |_, _| Ok(())).unwrap();
    let mut client = guest(services.clone());
    let code_request = || {
        Request::SendEmailCode(pb::SendEmailCodeRequest {
            email: "USER42@example.test".into(),
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
        })
    };
    let Response::SendEmailCode(challenge) = client.request(code_request()).unwrap() else {
        panic!("Expected a verification challenge");
    };
    assert_eq!(
        guest(services).request(code_request()),
        Err(ErrorCode::RateLimited)
    );
    let code = client.challenge.as_ref().unwrap().code.clone();
    client
        .request(Request::Login(pb::LoginRequest {
            code,
            challenge_id: challenge.challenge_id,
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
        }))
        .unwrap();
    assert_eq!(
        client.request(text_request()),
        Err(ErrorCode::InvalidArgument)
    );
    let Request::SendMessage(mut valid) = text_request() else {
        unreachable!()
    };
    valid.conversation_id = (42i64 << 32) | 7;
    client.request(Request::SendMessage(valid)).unwrap();
    let Response::GetUpdates(page) = client
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected updates");
    };
    let Some(pb::sync_event::Update::Message(row)) = &page.events[0].update else {
        panic!("Expected message");
    };
    assert_eq!(row.sender_id, 42);
}
