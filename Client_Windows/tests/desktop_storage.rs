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
use ripple_client_core::{rl::Platform, Client};
use std::env;
use std::time::{Duration, Instant};
use storage::Storage;
use worker::Bridge;

fn wait(bridge: &Bridge, mut predicate: impl FnMut(&Event) -> bool) {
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
            // Avatar jobs run after Online, so keep checking during subsequent chat and draft operations.
            Event::Avatar(..) => panic!("unexpected avatar upload to the UI"),
            Event::AvatarUnavailable(..) | Event::ProfilesInvalidated => {
                panic!("foreground sync invalidated a visible profile")
            }
            _ => {}
        }
    }
}

fn check_foreground_sync(bridge: &Bridge, uid: i32, version: &[u8]) {
    assert!(!version.is_empty());
    wait(bridge, |event| {
        matches!(event, Event::Avatar(id, file, photo)
            if *id == uid && file == version && !photo.pixels.is_empty())
    });
    let cache = Storage::open().unwrap();
    let key = format!("{uid}.avatar.{uid}");
    let jpeg = std::fs::read(env::var("RIPPLE_TEST_JPEG").unwrap()).unwrap();
    for _ in 0..2 {
        let mut published = false;
        bridge.send(UserAction::Sync);
        wait(bridge, |event| {
            if let Event::Home(home) = event {
                assert_eq!(home.uid(), uid);
                assert_eq!(home.avatar_version(uid), Some(version));
                assert!(
                    home.contact(BOT).is_some(),
                    "contacts disappeared during sync"
                );
                published = true;
            }
            matches!(event, Event::Online(true))
        });
        assert!(published, "foreground sync did not publish a snapshot");
        assert_eq!(
            cache.get::<Vec<u8>>(&key).unwrap().as_deref(),
            Some(jpeg.as_slice())
        );
    }
}

fn check_security_center(bridge: &Bridge, uid: i32) {
    let markers = model::CenterPreferences {
        viewed: vec!["synthetic".into()],
        dismissed: true,
    };
    bridge.send(UserAction::CenterPreferences(uid, markers));
    bridge.send(UserAction::HistoryRequest(Platform::Android as i32));
    let mut pending = None;
    wait(bridge, |event| {
        if let Event::Security(center, active) = event {
            assert_eq!(center.platform, Platform::WindowsDesktop as i32);
            assert!(active.is_none());
            pending = center
                .tickets
                .iter()
                .find(|item| {
                    item.source == Platform::Android as i32
                        && item.target == center.platform
                        && item.state == 1
                })
                .cloned();
        }
        matches!(event, Event::HistoryRequested)
    });
    let pending = pending.expect("desktop request missing");
    assert!(!pending.code.is_empty());
    let id = pending.id.clone();
    bridge.send(UserAction::HistoryReview(Box::new(pending), false));
    wait(
        bridge,
        |event| matches!(event, Event::Security(center, None) if center.tickets.iter().any(|t| t.id == id && t.state == 4)),
    );
    let db = Storage::open().unwrap();
    let restored = db
        .get::<model::CenterPreferences>(&format!("{uid}.center"))
        .unwrap()
        .unwrap();
    assert!(restored.dismissed);
    assert_eq!(restored.viewed, ["synthetic"]);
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
    resumed
        .set_device_secret(&restored.id.device_secret)
        .unwrap();
    resumed.resume(&restored.id.access).unwrap();
    assert_eq!(resumed.user_id(), uid);
    let avatar = resumed.find_user(uid).unwrap().avatar_file_id;
    drop(resumed);
    drop(restored);
    let bridge = Bridge::start(0);
    wait(&bridge, |event| matches!(event, Event::Online(true)));
    check_foreground_sync(&bridge, uid, &avatar);
    check_security_center(&bridge, uid);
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
