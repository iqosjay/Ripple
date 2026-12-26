//! Exercise the real encrypted Windows profile with disposable loopback credentials.
#![cfg(all(windows, debug_assertions))]
#![allow(dead_code)]
#[path = "../src/calls_media.rs"]
mod calls_media;
#[path = "../src/media.rs"]
mod media;
#[path = "../src/model.rs"]
mod model;
#[path = "../src/storage.rs"]
mod storage;
#[path = "../src/web_surface.rs"]
mod web_surface;
#[path = "../src/worker.rs"]
mod worker;

use model::{Event, SendItem, UserAction, ARCHIVE, BOT};
use ripple_client_core::{pb::Platform, Client};
use std::env;
use std::time::{Duration, Instant};
use storage::Storage;
use worker::Bridge;

fn wait(bridge: &Bridge, predicate: impl Fn(&Event) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let event = bridge
            .events
            .recv_timeout(end.saturating_duration_since(Instant::now()))
            .expect("missing desktop event");
        match &event {
            Event::Info(msg) | Event::Failure(msg) => panic!("desktop failure {msg}"),
            Event::Login => panic!("unexpected login"),
            event if predicate(event) => return,
            _ => {}
        }
    }
}

#[test]
#[ignore = "Run with the loopback fixture in tools/check_desktop.py"]
fn restore_encrypted_session() {
    let port = env::var("RIPPLE_TEST_PORT").unwrap().parse().unwrap();
    let (endpoint, ca, root) = storage::endpoint().unwrap();
    assert_eq!(endpoint, format!("127.0.0.1:{port}"));
    assert!(root.starts_with(env::temp_dir()));
    let email = env::var("RIPPLE_TEST_EMAIL").unwrap();
    assert!(email.ends_with("@example.test"));
    let open = |device: &[u8]| {
        Client::open("127.0.0.1", port, &ca, device, Platform::WindowsDesktop).unwrap()
    };
    let mut db = Storage::open().unwrap();
    let mut client = open(&db.id.device);
    client
        .login(&email, env::var("RIPPLE_TEST_PASSWORD").unwrap().as_bytes())
        .unwrap();
    let uid = client.user_id();
    db.sign_in(&client).unwrap();
    drop(db);
    drop(client);
    let restored = Storage::open().unwrap();
    let mut resumed = open(&restored.id.device);
    resumed.resume(&restored.id.access).unwrap();
    assert_eq!(resumed.user_id(), uid);
    drop(resumed);
    drop(restored);
    let bridge = Bridge::start(0);
    wait(&bridge, |event| matches!(event, Event::Online(true)));
    bridge.send(UserAction::Open(BOT));
    wait(
        &bridge,
        |event| matches!(event,Event::History(BOT,v,false) if v.messages.len()==4),
    );
    let op = ripple_client_core::operation();
    bridge.send(UserAction::Send(SendItem {
        room: BOT,
        op: op.clone(),
        text: "Local test".into(),
        media: None,
    }));
    wait(
        &bridge,
        |event| matches!(event,Event::Sent(k,true) if *k==op),
    );
    wait(
        &bridge,
        |event| matches!(event,Event::History(BOT,v,false) if v.messages.len()==6),
    );
    bridge.send(UserAction::Draft(BOT, "Local draft".into()));
    wait(
        &bridge,
        |event| matches!(event,Event::Home(s) if s.dialog(BOT).draft=="Local draft" && s.unsynced.is_empty()),
    );
    bridge.send(UserAction::Patch(BOT, ARCHIVE, true, -2));
    wait(
        &bridge,
        |event| matches!(event,Event::Home(s) if s.dialog(BOT).archived && !s.dialog(BOT).pinned),
    );
    bridge.send(UserAction::Patch(BOT, ARCHIVE, false, -2));
    wait(
        &bridge,
        |event| matches!(event,Event::Home(s) if !s.dialog(BOT).archived),
    );
    bridge.send(UserAction::Draft(BOT, "Desktop draft".into()));
    wait(
        &bridge,
        |event| matches!(event,Event::Home(s) if s.dialog(BOT).draft=="Desktop draft" && s.unsynced.is_empty()),
    );
    bridge.send(UserAction::Quit);
    while bridge.events.recv_timeout(Duration::from_secs(5)).is_ok() {}
}
