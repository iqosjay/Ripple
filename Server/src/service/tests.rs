use super::*;
use crate::{
    common::{clock::unix_millis, valid_id},
    demo::SIGN_IN_CODE,
    session::SessionKey,
};
use auth_service::CODE_TTL;
use ripple_wire::{
    demo::{CHAT_ID, USERS},
    pb::{request::Payload as Request, response::Payload as Response, ErrorCode},
};
use std::time::{Duration, Instant};
use uuid::Uuid;

mod contacts;
mod groups;
mod profiles;
mod receipts;
mod routing;
mod transfer;

fn guest(server: Services) -> Client {
    Client::new(
        server,
        pb::Device {
            platform: pb::Platform::WindowsCli as i32,
            device_id: Uuid::new_v4().as_bytes().to_vec(),
        },
        false,
    )
}

fn pending(server: Services, account: usize) -> (Client, pb::LoginRequest) {
    let mut client = guest(server);
    let id = Uuid::new_v4();
    client.challenge = Some(Challenge {
        user_id: USERS[account].id,
        id,
        code: SIGN_IN_CODE.into(),
        deadline: Instant::now() + CODE_TTL,
        attempts: 3,
    });
    (
        client,
        pb::LoginRequest {
            code: SIGN_IN_CODE.into(),
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
            challenge_id: id.as_bytes().to_vec(),
        },
    )
}

fn logged_in(server: Services, account: usize) -> Client {
    let (mut client, login) = pending(server, account);
    let Response::Login(reply) = client.request(Request::Login(login)).unwrap() else {
        panic!("Expected login");
    };
    let session = reply.session.unwrap();
    assert!(session.refresh_token.is_empty() && session.access_token.is_empty());
    assert_eq!(
        session.account.unwrap().profile.unwrap().user_id,
        USERS[account].id
    );
    client
}

fn push_client(server: &Services, account: usize) -> Client {
    let (mut client, login) = pending(server.clone(), account);
    client.push_enabled = true;
    client.request(Request::Login(login)).unwrap();
    client
}

fn text_request() -> Request {
    text_message("Example")
}

fn text_message(text: &str) -> Request {
    Request::SendMessage(pb::SendMessageRequest {
        conversation_id: CHAT_ID,
        client_message_id: Uuid::new_v4().as_bytes().to_vec(),
        body: Some(pb::MessageBody {
            content: Some(pb::message_body::Content::Text(pb::TextContent {
                text: text.into(),
                mentions: Vec::new(),
            })),
        }),
    })
}

#[tokio::test]
async fn multiline_text_survives_retry_push_and_history_without_normalization() {
    let server = crate::demo::server();
    let mut sender = push_client(&server, 0);
    let mut peer = push_client(&server, 1);
    for invalid in ["\n  \n", "a\r\nb", "a\tb", "a\u{1b}b", "a\u{9b}b"] {
        assert_eq!(
            sender.request(text_message(invalid)),
            Err(ErrorCode::InvalidArgument)
        );
    }
    let request = text_message("\n 涟音 🌊\n\nsecond line \n");
    let Request::SendMessage(input) = &request else {
        unreachable!()
    };
    let sent = sender.request(request.clone()).unwrap();
    assert_eq!(sent, sender.request(request.clone()).unwrap());
    let Response::GetUpdates(page) = peer
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected history");
    };
    assert_eq!(page.events.len(), 1);
    let event = &page.events[0];
    let Some(pb::sync_event::Update::Message(message)) = &event.update else {
        panic!("Expected message");
    };
    assert_eq!(message.body, input.body);
    for (client, viewer) in [(&mut sender, 0), (&mut peer, 1)] {
        let push = tokio::time::timeout(Duration::from_secs(1), client.next_event())
            .await
            .unwrap()
            .unwrap();
        let Some(pb::sync_event::Update::Message(row)) = &push.update else {
            panic!("Expected message");
        };
        assert_eq!(row.body, input.body);
        assert_eq!(row.author_summary.is_some(), viewer == 0);
        assert_eq!(row.my_receipt.is_some(), viewer == 1);
        if viewer == 1 {
            assert_eq!(&push, event);
        }
    }
}

async fn expect_no_event(client: &mut Client) {
    assert!(
        tokio::time::timeout(Duration::from_millis(10), client.next_event())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn pushes_catch_up_in_order_for_sender_and_peer_and_exclude_history() {
    let server = crate::demo::server();
    let mut alice = push_client(&server, 0);
    alice.request(text_request()).unwrap();
    let mut bob = push_client(&server, 1);
    let mut guest = guest(server.clone());
    guest.push_enabled = true;
    let mut legacy = android(&server, Uuid::new_v4());
    let (_, session) = android_login(&server, Uuid::from_slice(&legacy.device.device_id).unwrap());
    legacy.request(resume(&session)).unwrap();
    for _ in 0..100 {
        let request = text_request();
        alice.request(request.clone()).unwrap();
        alice.request(request).unwrap();
    }
    let Response::GetUpdates(page) = bob
        .request(Request::GetUpdates(pb::GetUpdatesRequest {
            limit: 128,
            after_seq: 0,
        }))
        .unwrap()
    else {
        panic!("Expected history");
    };
    assert_eq!(page.events.len(), 101);
    tokio::time::timeout(Duration::from_secs(2), async {
        for event in page.events {
            let sent = alice.next_event().await.unwrap();
            assert_eq!(sent.sync_seq, event.sync_seq);
            let Some(pb::sync_event::Update::Message(message)) = sent.update else {
                panic!("Expected message");
            };
            assert!(message.author_summary.is_some() && message.my_receipt.is_none());
            if event.sync_seq > 1 {
                assert_eq!(bob.next_event().await.unwrap(), event);
            }
        }
    })
    .await
    .unwrap();
    for client in [&mut alice, &mut bob, &mut guest, &mut legacy] {
        expect_no_event(client).await;
    }
}

#[tokio::test]
async fn queued_notifications_do_not_authorize_replaced_expired_or_logged_out_sessions() {
    let server = crate::demo::server();
    let mut old = push_client(&server, 0);
    let mut peer = push_client(&server, 1);
    let device = Uuid::new_v4();
    let (_, session) = android_login(&server, device);
    let mut mobile = android(&server, device);
    mobile.push_enabled = true;
    mobile.request(resume(&session)).unwrap();
    peer.request(text_request()).unwrap();
    let _replacement = push_client(&server, 0);
    peer.request(Request::Logout(Default::default())).unwrap();
    let key = SessionKey {
        user_id: USERS[0].id,
        platform: pb::Platform::Android as i32,
    };
    server
        .0
        .sessions
        .write()
        .unwrap()
        .session_mut(key)
        .access_expires_at = unix_millis();
    for client in [&mut old, &mut peer, &mut mobile] {
        expect_no_event(client).await;
    }
    mobile.request(refresh(&session)).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(1), mobile.next_event())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.sync_seq, 1);
}

fn android(server: &Services, device: Uuid) -> Client {
    Client::new(
        server.clone(),
        pb::Device {
            platform: pb::Platform::Android as i32,
            device_id: device.as_bytes().to_vec(),
        },
        false,
    )
}

fn android_login(server: &Services, device: Uuid) -> (Client, pb::Session) {
    let (mut client, login) = pending(server.clone(), 0);
    client.device = android(server, device).device;
    let Response::Login(reply) = client.request(Request::Login(login)).unwrap() else {
        panic!("Expected login");
    };
    (client, reply.session.unwrap())
}

fn resume(session: &pb::Session) -> Request {
    Request::ResumeSession(pb::ResumeSessionRequest {
        access_token: session.access_token.clone(),
    })
}

fn refresh(session: &pb::Session) -> Request {
    Request::RefreshSession(pb::RefreshSessionRequest {
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        refresh_token: session.refresh_token.clone(),
    })
}

#[test]
fn android_reconnects_only_on_the_same_device_and_preserves_cli() {
    let server = crate::demo::server();
    let device = Uuid::new_v4();
    let mut cli = logged_in(server.clone(), 0);
    let (original, session) = android_login(&server, device);
    assert!(valid_id(&session.session_id));
    assert_eq!(session.access_token.len(), 32);
    assert_eq!(session.refresh_token.len(), 32);
    assert!(session.access_token != session.refresh_token);
    assert!(session.access_expires_at > unix_millis());
    assert!(session.refresh_expires_at > session.access_expires_at);
    let mut other_device = android(&server, Uuid::new_v4());
    let mut windows = guest(server.clone());
    windows.device = original.device.clone();
    windows.device.platform = pb::Platform::WindowsCli as i32;
    for request in [resume(&session), refresh(&session)] {
        assert!(matches!(
            other_device.request(request.clone()),
            Err(ErrorCode::Unauthenticated)
        ));
        assert!(matches!(
            windows.request(request),
            Err(ErrorCode::UnsupportedMethod)
        ));
    }
    assert!(other_device.identity.is_none());
    let mut next = android(&server, device);
    let Response::ResumeSession(reply) = next.request(resume(&session)).unwrap() else {
        panic!("Expected resume");
    };
    assert_eq!(reply.session_id, session.session_id);
    assert_eq!(reply.account, session.account);
    drop(original);
    next.request(Request::GetUpdates(Default::default()))
        .unwrap();
    cli.request(Request::GetUpdates(Default::default()))
        .unwrap();
}

#[test]
fn expired_access_can_refresh_and_retry_a_lost_response() {
    let server = crate::demo::server();
    let device = Uuid::new_v4();
    let (mut original, session) = android_login(&server, device);
    let key = SessionKey {
        user_id: USERS[0].id,
        platform: pb::Platform::Android as i32,
    };
    server
        .0
        .sessions
        .write()
        .unwrap()
        .session_mut(key)
        .access_expires_at = unix_millis();
    assert!(matches!(
        original.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::Unauthenticated)
    ));
    let mut next = android(&server, device);
    assert!(matches!(
        next.request(resume(&session)),
        Err(ErrorCode::Unauthenticated)
    ));
    let request = refresh(&session);
    let Response::RefreshSession(reply) = next.request(request.clone()).unwrap() else {
        panic!("Expected refresh");
    };
    let rotated = reply.session.unwrap();
    assert_eq!(rotated.session_id, session.session_id);
    assert!(rotated.access_token != session.access_token);
    assert!(rotated.refresh_token != session.refresh_token);
    for mut retry in [next, android(&server, device)] {
        let Response::RefreshSession(reply) = retry.request(request.clone()).unwrap() else {
            panic!("Expected refresh replay");
        };
        assert!(reply.session.as_ref() == Some(&rotated));
        retry
            .request(Request::GetUpdates(Default::default()))
            .unwrap();
    }
    let mut reconnect = android(&server, device);
    assert!(matches!(
        reconnect.request(refresh(&session)),
        Err(ErrorCode::Unauthenticated)
    ));
    assert!(matches!(
        reconnect.request(resume(&session)),
        Err(ErrorCode::Unauthenticated)
    ));
    let Request::RefreshSession(mut conflict) = request.clone() else {
        unreachable!()
    };
    conflict.refresh_token = rotated.refresh_token.clone();
    assert!(matches!(
        reconnect.request(Request::RefreshSession(conflict.clone())),
        Err(ErrorCode::IdempotencyMismatch)
    ));
    conflict.operation_id.clear();
    assert!(matches!(
        reconnect.request(Request::RefreshSession(conflict)),
        Err(ErrorCode::InvalidArgument)
    ));
    reconnect.request(resume(&rotated)).unwrap();
    reconnect.request(refresh(&rotated)).unwrap();
    assert!(matches!(
        reconnect.request(request),
        Err(ErrorCode::Unauthenticated)
    ));
}

#[test]
fn replacement_logout_and_expiry_reject_android_credentials_and_replays() {
    let server = crate::demo::server();
    let device = Uuid::new_v4();
    let (mut first, initial) = android_login(&server, device);
    let replay = refresh(&initial);
    let Response::RefreshSession(reply) = first.request(replay.clone()).unwrap() else {
        panic!("Expected refresh");
    };
    let old = reply.session.unwrap();
    let (mut replacement, active) = android_login(&server, device);
    assert!(matches!(
        first.request(Request::Logout(Default::default())),
        Err(ErrorCode::SessionReplaced)
    ));
    let mut next = android(&server, device);
    for request in [resume(&old), refresh(&old), replay] {
        assert!(matches!(
            next.request(request),
            Err(ErrorCode::Unauthenticated)
        ));
    }
    next.request(resume(&active)).unwrap();
    replacement
        .request(Request::Logout(Default::default()))
        .unwrap();
    assert!(matches!(
        next.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::SessionReplaced)
    ));
    for request in [resume(&active), refresh(&active)] {
        assert!(matches!(
            android(&server, device).request(request),
            Err(ErrorCode::Unauthenticated)
        ));
    }
    let (_, expiring) = android_login(&server, device);
    let key = SessionKey {
        user_id: USERS[0].id,
        platform: pb::Platform::Android as i32,
    };
    server
        .0
        .sessions
        .write()
        .unwrap()
        .session_mut(key)
        .refresh_expires_at = unix_millis();
    assert!(matches!(
        android(&server, device).request(refresh(&expiring)),
        Err(ErrorCode::Unauthenticated)
    ));
}

fn code_request(email: &str) -> Request {
    Request::SendEmailCode(pb::SendEmailCodeRequest {
        email: email.into(),
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
    })
}

#[test]
fn a_missing_operator_cannot_issue_a_challenge() {
    let mut server = crate::demo::server();
    Arc::get_mut(&mut server.0).unwrap().auth.deliver = |_, _| Err(io::ErrorKind::NotFound.into());
    let mut client = guest(server);
    assert_eq!(
        client.request(code_request("other@example.test")),
        Err(ErrorCode::InvalidArgument)
    );
    assert_eq!(
        client.request(code_request(USERS[0].email)),
        Err(ErrorCode::Unavailable)
    );
    assert!(client.challenge.is_none());
}

#[test]
fn both_demo_accounts_require_their_own_challenge_for_the_fixed_code() {
    let server = crate::demo::server();
    let mut previous = None;
    for user in USERS {
        let mut client = guest(server.clone());
        let Response::SendEmailCode(reply) = client.request(code_request(user.email)).unwrap()
        else {
            panic!("Expected a verification challenge");
        };
        assert_eq!(
            client.request(code_request(user.email)),
            Err(ErrorCode::RateLimited)
        );
        let id = Uuid::from_slice(&reply.challenge_id).unwrap();
        assert_ne!(previous.replace(id), Some(id));
        let login = Request::Login(pb::LoginRequest {
            code: "123456".into(),
            challenge_id: reply.challenge_id,
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
        });
        assert_eq!(
            guest(server.clone()).request(login.clone()),
            Err(ErrorCode::InvalidCode)
        );
        let Response::Login(reply) = client.request(login).unwrap() else {
            panic!("Expected login");
        };
        let account = reply.session.unwrap().account.unwrap();
        assert_eq!(account.profile.unwrap().user_id, user.id);
        assert!(client.challenge.is_none());
    }
}

#[test]
fn only_the_original_connection_can_redeem_a_live_challenge() {
    let server = crate::demo::server();
    let (mut client, login) = pending(server.clone(), 0);
    let mut other = guest(server);
    assert_eq!(
        other.request(Request::Login(login.clone())),
        Err(ErrorCode::InvalidCode)
    );
    client.challenge.as_mut().unwrap().deadline = Instant::now();
    assert_eq!(
        client.request(Request::Login(login)),
        Err(ErrorCode::InvalidCode)
    );
    assert!(client.identity.is_none());
}

#[test]
fn incorrect_codes_exhaust_attempts_and_cannot_unlock_chat() {
    let (mut client, login) = pending(crate::demo::server(), 0);
    let mut wrong = login.clone();
    wrong.code.clear();
    for _ in 0..3 {
        assert_eq!(
            client.request(Request::Login(wrong.clone())),
            Err(ErrorCode::InvalidCode)
        );
    }
    assert_eq!(
        client.request(Request::Login(login)),
        Err(ErrorCode::InvalidCode)
    );
    assert_eq!(
        client.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::Unauthenticated)
    );
}

#[test]
fn retry_is_idempotent_and_replacement_invalidates_previous_session() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server.clone(), 1);
    let request = pb::SendMessageRequest {
        conversation_id: CHAT_ID,
        client_message_id: Uuid::new_v4().as_bytes().to_vec(),
        body: Some(pb::MessageBody {
            content: Some(pb::message_body::Content::Text(pb::TextContent {
                text: "Hello 🌊".into(),
                mentions: Vec::new(),
            })),
        }),
    };
    let sent = alice
        .request(Request::SendMessage(request.clone()))
        .unwrap();
    assert_eq!(alice.request(Request::SendMessage(request)).unwrap(), sent);
    let Response::GetUpdates(page) = bob
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected updates");
    };
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events[0].sync_seq, 1);

    let mut replacement = logged_in(server, 0);
    assert_eq!(
        alice.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::SessionReplaced)
    );
    replacement
        .request(Request::Logout(Default::default()))
        .unwrap();
    assert_eq!(
        replacement.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::Unauthenticated)
    );
}
