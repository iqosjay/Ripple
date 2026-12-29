use super::*;
use rl::{
    call_event::Update,
    CallState::*,
    Platform::{self, Android, LinuxCli, LinuxDesktop, Web, WindowsCli, WindowsDesktop},
};
use tokio::time::{timeout, Duration, Instant};

const ALICE: i32 = 12001;
const BOB: i32 = 12002;

fn identity(user: i32, platform: Platform) -> Identity {
    Identity {
        key: SessionKey {
            user_id: user,
            platform: platform as i32,
        },
        session_id: Uuid::new_v4().as_bytes().to_vec(),
    }
}

fn subscribe(calls: &Calls, user: i32, platform: Platform) -> Endpoint {
    let mut endpoint = None;
    calls
        .watch(&mut endpoint, &identity(user, platform), true)
        .unwrap();
    endpoint.unwrap()
}

fn start(id: Uuid, peer: i32) -> Request {
    Request::StartCall(rl::StartCallRequest {
        call_id: id.as_bytes().to_vec(),
        peer_id: peer,
        kind: CallKind::Video as i32,
    })
}

fn change(id: Uuid, state: CallState) -> Request {
    Request::ChangeCall(rl::ChangeCallRequest {
        call_id: id.as_bytes().to_vec(),
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        state: state as i32,
    })
}

fn send(id: Uuid, sequence: u64, content: Content) -> Request {
    Request::SendSignal(rl::SendSignalRequest {
        signal: Some(rl::Signal {
            call_id: id.as_bytes().to_vec(),
            sequence,
            content: Some(content),
        }),
    })
}

fn offer() -> Content {
    Content::OfferSdp("v=0\r\ns=Test\r\n".into())
}

fn answer() -> Content {
    Content::AnswerSdp("v=0\r\ns=Test\r\n".into())
}

fn candidate() -> Content {
    Content::Candidate(rl::IceCandidate {
        candidate: "candidate:1 1 udp 100 192.0.2.5 1234 typ host".into(),
        sdp_mid: "audio".into(),
        sdp_mline_index: Some(0),
    })
}

fn rpc(endpoint: &Endpoint, request: Request) -> Result<Response> {
    endpoint.handle(request, |_| Ok(()))
}

fn event(endpoint: &Endpoint, peer: i32, id: Uuid) -> Update {
    let payload = endpoint.calls.registry().pop(endpoint.owner, peer).unwrap();
    assert_eq!(payload.call_id, id.as_bytes());
    assert_eq!(payload.kind(), CallKind::Video);
    assert_eq!(payload.peer_id, peer);
    payload.update.unwrap()
}

fn state(endpoint: &Endpoint, peer: i32, id: Uuid, expected: CallState) {
    assert_eq!(event(endpoint, peer, id), Update::State(expected as i32));
}

fn setup() -> (Calls, Endpoint, Endpoint, Uuid) {
    let calls = Calls::default();
    let a = subscribe(&calls, ALICE, Android);
    let b = subscribe(&calls, BOB, WindowsDesktop);
    let id = Uuid::new_v4();
    (calls, a, b, id)
}

#[test]
fn terminal_record_replays_exactly_and_never_holds_the_registry_during_storage() {
    let (calls, caller, receiver, id) = setup();
    rpc(&caller, start(id, BOB)).unwrap();
    rpc(&receiver, change(id, Accepted)).unwrap();
    let finish = change(id, Ended);
    let mut saved = None;
    for _ in 0..2 {
        receiver
            .dispatch(
                finish.clone(),
                |_| Ok(()),
                |record| {
                    assert!(calls.registry.try_lock().is_ok());
                    assert_eq!((record.caller, record.callee), (ALICE, BOB));
                    assert_eq!(record.details.call_id, id.as_bytes());
                    assert_eq!(record.details.result(), Ended);
                    assert_eq!(record.details.kind(), CallKind::Video);
                    assert!(record.ended_at >= record.details.started_at);
                    let item = (record.ended_at, record.details);
                    assert_eq!(saved.get_or_insert_with(|| item.clone()), &item);
                    Ok(())
                },
            )
            .unwrap();
    }
    drop(receiver);
    assert!(calls.registry().pending.is_empty());
}

#[test]
fn only_supported_subscribers_and_friends_can_reach_an_endpoint() {
    let calls = Calls::default();
    for platform in [WindowsCli, LinuxCli, LinuxDesktop, Web] {
        assert_eq!(
            calls.watch(&mut None, &identity(ALICE, platform), true),
            Err(ErrorCode::PermissionDenied)
        );
    }
    let a = subscribe(&calls, ALICE, Android);
    let id = Uuid::new_v4();
    assert_eq!(rpc(&a, start(id, ALICE)), Err(ErrorCode::InvalidArgument));
    assert_eq!(
        rpc(&a, start(id, crate::service::bot::ID)),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        rpc(&a, start(Uuid::nil(), BOB)),
        Err(ErrorCode::InvalidArgument)
    );
    assert_eq!(rpc(&a, start(id, BOB)), Err(ErrorCode::PeerOffline));
    let b = subscribe(&calls, BOB, Android);
    assert_eq!(
        a.handle(start(id, BOB), |peer| {
            assert_eq!(peer, BOB);
            Err(ErrorCode::PermissionDenied)
        }),
        Err(ErrorCode::PermissionDenied)
    );
    assert!(calls.registry().pop(b.owner, ALICE).is_none());
    rpc(&a, start(id, BOB)).unwrap();
    let stranger = subscribe(&calls, BOB + 1, Android);
    assert_eq!(
        rpc(&stranger, change(id, Accepted)),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        rpc(&stranger, send(id, 1, candidate())),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(rpc(&a, change(id, Accepted)), Err(ErrorCode::Conflict));
    assert_eq!(rpc(&b, change(id, Cancelled)), Err(ErrorCode::Conflict));
    assert_eq!(rpc(&b, send(id, 1, candidate())), Err(ErrorCode::Conflict));
    assert_eq!(
        b.handle(change(id, Accepted), |_| Err(ErrorCode::PermissionDenied)),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(rpc(&a, change(id, Missed)), Err(ErrorCode::InvalidArgument));
    let invalid = Request::ChangeCall(rl::ChangeCallRequest {
        call_id: id.as_bytes().to_vec(),
        operation_id: vec![0; 15],
        state: Accepted as i32,
    });
    assert_eq!(rpc(&b, invalid), Err(ErrorCode::InvalidArgument));
    rpc(&b, change(id, Rejected)).unwrap();
    state(&a, BOB, id, Rejected);
}

#[test]
fn single_winner_across_platforms_and_account_wide_busy() {
    let (calls, a, desktop, id) = setup();
    let phone = subscribe(&calls, BOB, Android);
    let other_caller = subscribe(&calls, ALICE, WindowsDesktop);
    let third = subscribe(&calls, ALICE + 2, Android);
    rpc(&a, start(id, BOB)).unwrap();
    state(&desktop, ALICE, id, Ringing);
    state(&phone, ALICE, id, Ringing);
    assert_eq!(
        rpc(&other_caller, start(Uuid::new_v4(), ALICE + 2)),
        Err(ErrorCode::CallBusy)
    );
    assert_eq!(
        rpc(&third, start(Uuid::new_v4(), BOB)),
        Err(ErrorCode::CallBusy)
    );
    let (winner, loser) = std::thread::scope(|scope| {
        let x = scope.spawn(|| rpc(&desktop, change(id, Accepted)));
        let y = scope.spawn(|| rpc(&phone, change(id, Accepted)));
        match (x.join().unwrap(), y.join().unwrap()) {
            (Ok(_), Err(ErrorCode::CallEnded)) => (&desktop, &phone),
            (Err(ErrorCode::CallEnded), Ok(_)) => (&phone, &desktop),
            results => panic!("Unexpected simultaneous decisions: {results:?}"),
        }
    });
    state(&a, BOB, id, Accepted);
    state(loser, ALICE, id, Ended);
    assert_eq!(rpc(loser, change(id, Ended)), Err(ErrorCode::CallEnded));
    assert_eq!(
        rpc(loser, send(id, 1, candidate())),
        Err(ErrorCode::CallEnded)
    );
    rpc(&a, send(id, 1, offer())).unwrap();
    assert!(matches!(event(winner, ALICE, id), Update::Signal(_)));
    assert!(calls.registry().pop(loser.owner, ALICE).is_none());
    rpc(winner, change(id, Ended)).unwrap();
    state(&a, BOB, id, Ended);
}

#[test]
fn independent_sequences_and_ordered_bounded_signals() {
    let (calls, a, b, id) = setup();
    rpc(&a, start(id, BOB)).unwrap();
    state(&b, ALICE, id, Ringing);
    rpc(&b, change(id, Accepted)).unwrap();
    state(&a, BOB, id, Accepted);
    for bad in [
        Content::OfferSdp("".into()),
        Content::OfferSdp("a".repeat(65537)),
        Content::OfferSdp("a\0b".into()),
        Content::Candidate(rl::IceCandidate {
            candidate: "a".repeat(4097),
            ..Default::default()
        }),
        Content::Candidate(rl::IceCandidate {
            candidate: "a".into(),
            sdp_mid: "a".repeat(257),
            ..Default::default()
        }),
        Content::Candidate(rl::IceCandidate {
            candidate: "a\r\nb".into(),
            ..Default::default()
        }),
    ] {
        assert_eq!(rpc(&a, send(id, 1, bad)), Err(ErrorCode::InvalidArgument));
    }
    assert_eq!(
        rpc(&a, send(id, 0, candidate())),
        Err(ErrorCode::InvalidArgument)
    );
    assert_eq!(rpc(&a, send(id, 2, candidate())), Err(ErrorCode::Conflict));
    assert_eq!(rpc(&b, send(id, 1, offer())), Err(ErrorCode::Conflict));
    assert_eq!(rpc(&b, send(id, 1, answer())), Err(ErrorCode::Conflict));
    rpc(&a, send(id, 1, offer())).unwrap();
    assert_eq!(rpc(&a, send(id, 1, offer())), Err(ErrorCode::Conflict));
    assert_eq!(rpc(&a, send(id, 2, offer())), Err(ErrorCode::Conflict));
    assert_eq!(
        a.handle(send(id, 2, candidate()), |_| Err(
            ErrorCode::PermissionDenied
        )),
        Err(ErrorCode::PermissionDenied)
    );
    rpc(&a, send(id, 2, candidate())).unwrap();
    rpc(&b, send(id, 1, answer())).unwrap();
    rpc(&b, send(id, 2, candidate())).unwrap();
    for (target, peer, description) in [(&a, BOB, answer()), (&b, ALICE, offer())] {
        for (sequence, content) in [(1, description), (2, candidate())] {
            let Update::Signal(signal) = event(target, peer, id) else {
                panic!("Missing signal")
            };
            assert_eq!(signal.content, Some(content));
            assert_eq!(signal.sequence, sequence);
            assert_eq!(signal.call_id, id.as_bytes());
        }
    }
    calls
        .registry()
        .expire(id, Instant::now() + Duration::from_secs(60));
    rpc(&a, change(id, Ended)).unwrap();
    state(&b, ALICE, id, Ended);
}

#[tokio::test]
async fn cancellation_of_an_event_wait_does_not_consume_the_event() {
    let (calls, a, b, id) = setup();
    let first = timeout(Duration::from_secs(1), async {
        tokio::join!(b.wait(), async {
            tokio::task::yield_now().await;
            rpc(&a, start(id, BOB)).unwrap();
        })
    })
    .await
    .unwrap()
    .0;
    assert_eq!(first, ALICE);
    assert_eq!(b.wait().await, ALICE);
    assert!(calls.registry().pop(b.owner, BOB + 1).is_none());
    state(&b, ALICE, id, Ringing);
    rpc(&a, change(id, Cancelled)).unwrap();
    state(&b, ALICE, id, Cancelled);
}

#[test]
fn timeouts_retries_and_terminal_cleanup() {
    let (calls, a, b, id) = setup();
    for _ in 0..2 {
        assert_eq!(
            rpc(&a, start(id, BOB)),
            Ok(Response::StartCall(rl::StartCallResponse {
                state: Ringing as i32
            }))
        );
    }
    state(&b, ALICE, id, Ringing);
    assert!(calls.registry().pop(b.owner, ALICE).is_none());
    assert_eq!(
        rpc(&a, start(id, BOB + 1)),
        Err(ErrorCode::IdempotencyMismatch)
    );
    calls
        .registry()
        .expire(id, Instant::now() + Duration::from_secs(46));
    state(&a, BOB, id, Missed);
    state(&b, ALICE, id, Missed);
    {
        let registry = calls.registry();
        let missed = registry.pending.front().unwrap();
        assert_eq!(registry.pending.len(), 1);
        assert_eq!(missed.details.result(), Missed);
        assert_eq!(missed.details.duration_ms, 0);
        assert_eq!(missed.details.call_id, id.as_bytes());
    }
    assert_eq!(rpc(&b, change(id, Accepted)), Err(ErrorCode::CallEnded));
    assert_eq!(
        rpc(&a, start(id, BOB)),
        Ok(Response::StartCall(rl::StartCallResponse {
            state: Missed as i32
        }))
    );
    let id = Uuid::new_v4();
    rpc(&a, start(id, BOB)).unwrap();
    state(&b, ALICE, id, Ringing);
    let accept = change(id, Accepted);
    rpc(&b, accept.clone()).unwrap();
    rpc(&b, accept.clone()).unwrap();
    let Request::ChangeCall(mut misuse) = accept else {
        unreachable!()
    };
    misuse.state = Ended as i32;
    assert_eq!(
        rpc(&b, Request::ChangeCall(misuse)),
        Err(ErrorCode::IdempotencyMismatch)
    );
    state(&a, BOB, id, Accepted);
    assert!(calls.registry().pop(a.owner, BOB).is_none());
    rpc(&a, send(id, 1, offer())).unwrap();
    calls
        .registry()
        .expire(id, Instant::now() + Duration::from_secs(46));
    state(&b, ALICE, id, Ended);
    state(&a, BOB, id, Ended);
    assert!(calls.registry().pop(b.owner, ALICE).is_none());
}

#[test]
fn disconnect_one_ringing_platform_then_sign_out_winner_from_another_socket() {
    let (calls, a, b, id) = setup();
    let login = identity(BOB, Android);
    let mut other = None;
    calls.watch(&mut other, &login, true).unwrap();
    let other = other.unwrap();
    rpc(&a, start(id, BOB)).unwrap();
    drop(b);
    state(&other, ALICE, id, Ringing);
    rpc(&other, change(id, Accepted)).unwrap();
    state(&a, BOB, id, Accepted);
    calls.credentials_changed(&login, true);
    state(&a, BOB, id, Ended);
    assert_eq!(
        rpc(&other, send(id, 1, candidate())),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        rpc(&a, start(Uuid::new_v4(), BOB)),
        Err(ErrorCode::PeerOffline)
    );
}

#[test]
fn old_socket_drop_cannot_disconnect_a_replacement() {
    let (calls, a, b, id) = setup();
    rpc(&a, start(id, BOB)).unwrap();
    let replacement = subscribe(&calls, BOB, WindowsDesktop);
    state(&a, BOB, id, Missed);
    drop(b);
    let id = Uuid::new_v4();
    rpc(&a, start(id, BOB)).unwrap();
    state(&replacement, ALICE, id, Ringing);
    drop(a);
    state(&replacement, ALICE, id, Cancelled);
}

#[test]
fn opt_out_is_per_socket_and_never_replays_an_old_signal() {
    let (calls, a, desktop, id) = setup();
    let login = identity(BOB, Android);
    let mut phone = None;
    calls.watch(&mut phone, &login, true).unwrap();
    rpc(&a, start(id, BOB)).unwrap();
    calls.watch(&mut phone, &login, true).unwrap();
    state(phone.as_ref().unwrap(), ALICE, id, Ringing);
    calls.watch(&mut phone, &login, false).unwrap();
    state(&desktop, ALICE, id, Ringing);
    rpc(&desktop, change(id, Accepted)).unwrap();
    state(&a, BOB, id, Accepted);
    calls.watch(&mut phone, &login, true).unwrap();
    let phone = phone.unwrap();
    rpc(&a, send(id, 1, offer())).unwrap();
    assert!(calls.registry().pop(phone.owner, ALICE).is_none());
    assert_eq!(rpc(&phone, change(id, Ended)), Err(ErrorCode::CallEnded));
    assert!(matches!(event(&desktop, ALICE, id), Update::Signal(_)));
    calls.credentials_changed(&identity(BOB, WindowsDesktop), false);
    state(&a, BOB, id, Ended);
    assert_eq!(
        rpc(&desktop, change(id, Ended)),
        Err(ErrorCode::PermissionDenied)
    );
}

#[test]
fn backpressure_preserves_sequence_and_never_evicts_terminal_state() {
    let (calls, a, b, id) = setup();
    rpc(&a, start(id, BOB)).unwrap();
    state(&b, ALICE, id, Ringing);
    rpc(&b, change(id, Accepted)).unwrap();
    state(&a, BOB, id, Accepted);
    for seq in 1..=128 {
        rpc(&a, send(id, seq, candidate())).unwrap();
    }
    assert_eq!(
        rpc(&a, send(id, 129, candidate())),
        Err(ErrorCode::RateLimited)
    );
    for seq in 129..=256 {
        assert!(matches!(event(&b,ALICE,id), Update::Signal(s) if s.sequence == seq - 128));
        rpc(&a, send(id, seq, candidate())).unwrap();
    }
    let _ = event(&b, ALICE, id);
    assert_eq!(
        rpc(&a, send(id, 257, candidate())),
        Err(ErrorCode::RateLimited)
    );
    rpc(&a, change(id, Ended)).unwrap();
    state(&b, ALICE, id, Ended);
    assert!(calls.registry().pop(b.owner, ALICE).is_none());
}

#[test]
fn relay_grants_only_for_the_answering_endpoints_and_not_for_hangup_replay() {
    use aws_lc_rs::hmac;
    use base64::{engine::general_purpose::STANDARD, Engine};
    let secret = Uuid::new_v4().simple().to_string();
    let urls = "stun:example.org:3478,turn:example.org:3478?transport=udp,turn:example.org:3478?transport=tcp";
    assert!(turn::Turn::new(urls, "short").is_err());
    assert!(turn::Turn::new("https://example.org", &secret).is_err());
    let calls = Calls {
        turn: Some(Arc::new(turn::Turn::new(urls, &secret).unwrap())),
        ..Default::default()
    };
    let caller = subscribe(&calls, ALICE, Android);
    let receiver = subscribe(&calls, BOB, WindowsDesktop);
    let other = subscribe(&calls, BOB, Android);
    let id = Uuid::new_v4();
    rpc(&caller, start(id, BOB)).unwrap();
    assert!(caller.ice(id, Accepted).is_none());
    let request = change(id, Accepted);
    let Response::ChangeCall(reply) = rpc(&receiver, request.clone()).unwrap() else {
        unreachable!()
    };
    let alice = caller.ice(id, Accepted).unwrap();
    let bob = reply.ice.unwrap();
    assert!(other.ice(id, Accepted).is_none());
    assert!(alice.username != bob.username);
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes());
    for config in [alice, bob] {
        assert!(ripple_wire::ice::valid_config(&config));
        assert_eq!(config.urls.len(), 3);
        hmac::verify(
            &key,
            config.username.as_bytes(),
            &STANDARD.decode(config.credential).unwrap(),
        )
        .unwrap();
    }
    rpc(&caller, change(id, Ended)).unwrap();
    let Response::ChangeCall(reply) = rpc(&receiver, request).unwrap() else {
        unreachable!()
    };
    assert!(reply.ice.is_none());
}
