use super::*;
use crate::session::SessionKey;

fn identity(user_id: i32, platform: i32, generation: u8) -> Identity {
    Identity {
        key: SessionKey { user_id, platform },
        session_id: vec![generation; 16],
    }
}

fn listen(actions: &ChatActions, user: i32, platform: i32) -> Watch {
    actions.subscribe(
        &identity(user, platform, 1),
        i64::MAX,
        &ChangeEvents::default(),
    )
}

fn start(watch: &Watch, peer: i32, action: ChatAction, now: Instant) {
    watch.actions.registry().update(
        watch.user,
        &watch.queue,
        peer,
        Some(Activity {
            peer,
            action,
            until: now + HUMAN_TTL,
        }),
    );
}

fn pending(watch: &Watch) -> Vec<i32> {
    watch
        .queue
        .pending
        .lock()
        .unwrap()
        .iter()
        .copied()
        .collect()
}

#[test]
fn device_shutdown_preserves_the_other_devices_remaining_time() {
    let actions = ChatActions::default();
    let phone = listen(&actions, 2, 1);
    let desktop = listen(&actions, 2, 3);
    let target = listen(&actions, 3, 1);
    let also_target = listen(&actions, 3, 4);
    let unrelated = listen(&actions, 4, 2);
    let now = Instant::now();
    let later = now + Duration::from_millis(500);
    start(&phone, 3, ChatAction::Typing, now);
    start(&desktop, 3, ChatAction::RecordingVideo, later);
    assert_eq!(pending(&target), vec![2]);
    assert_eq!(pending(&also_target), vec![2]);
    assert!(pending(&unrelated).is_empty());
    assert!(pending(&desktop).is_empty());
    assert_eq!(
        actions.registry().resolve(3, 2, later),
        event(2, ChatAction::RecordingVideo, 6_000)
    );
    drop(desktop);
    assert_eq!(
        actions.registry().resolve(3, 2, later),
        event(2, ChatAction::Typing, 5_500)
    );
    assert_eq!(
        actions.registry().resolve(3, 2, now + HUMAN_TTL),
        event(2, ChatAction::Idle, 0)
    );
    drop(phone);
    assert!(!actions.registry().online.contains_key(&2));
}

#[test]
fn expired_conversations_are_not_announced_on_a_later_disconnect() {
    let actions = ChatActions::default();
    let sender = listen(&actions, 2, 1);
    start(&sender, 3, ChatAction::Typing, Instant::now() - HUMAN_TTL);
    let target = listen(&actions, 3, 1);
    drop(sender);
    assert!(pending(&target).is_empty());
}

#[test]
fn stale_stops_and_replaced_logins_cannot_reset_a_newer_action() {
    let actions = ChatActions::default();
    let phone = listen(&actions, 2, 1);
    let previous = listen(&actions, 3, 1);
    let next = listen(&actions, 4, 1);
    let now = Instant::now();
    start(&phone, 3, ChatAction::Typing, now);
    previous.queue.pending.lock().unwrap().clear();
    start(&phone, 4, ChatAction::RecordingAudio, now);
    phone.clear(3);
    assert_eq!(pending(&previous), vec![2]);
    assert_eq!(pending(&next), vec![2]);
    assert_eq!(
        actions.registry().resolve(3, 2, now),
        event(2, ChatAction::Idle, 0)
    );
    assert_eq!(
        actions.registry().resolve(4, 2, now),
        event(2, ChatAction::RecordingAudio, 6_000)
    );

    let replacement = identity(2, 1, 2);
    let active = actions.subscribe(&replacement, i64::MAX, &ChangeEvents::default());
    actions.credentials_changed(&replacement, false);
    assert_eq!(
        actions.registry().resolve(4, 2, now),
        event(2, ChatAction::Idle, 0)
    );
    start(&active, 4, ChatAction::Typing, now);
    start(&phone, 4, ChatAction::RecordingVideo, now);
    drop(phone);
    assert_eq!(
        actions.registry().resolve(4, 2, now),
        event(2, ChatAction::Typing, 6_000)
    );
    actions.credentials_changed(&replacement, true);
    assert_eq!(
        actions.registry().resolve(4, 2, now),
        event(2, ChatAction::Idle, 0)
    );
}

#[tokio::test]
async fn pending_markers_are_coalesced_and_bounded() {
    let queue = Queue::default();
    for peer in 2..(MAX_PENDING as i32 + 5) {
        queue.notify(peer);
        queue.notify(peer);
    }
    assert_eq!(queue.pending.lock().unwrap().len(), MAX_PENDING);
    assert_eq!(queue.next().await, 5);
}

#[test]
fn per_connection_burst_budget_recovers_gradually() {
    let actions = ChatActions::default();
    let mut watch = listen(&actions, 2, 1);
    let now = Instant::now();
    for _ in 0..BURST {
        assert_eq!(watch.admit(now), Ok(()));
    }
    assert_eq!(watch.admit(now), Err(ErrorCode::RateLimited));
    start(&watch, 3, ChatAction::RecordingAudio, now);
    assert!(watch.is_active(3));
    assert!(!watch.is_active(4));
    watch.refresh(i64::MAX);
    assert_eq!(watch.admit(now), Err(ErrorCode::RateLimited));
    watch.clear(3);
    assert!(!watch.is_active(3));
    assert_eq!(watch.admit(now + REFILL), Ok(()));
    assert_eq!(watch.admit(now + REFILL), Err(ErrorCode::RateLimited));
}
