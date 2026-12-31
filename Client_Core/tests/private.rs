use ripple_client_core::{
    operation,
    rl::{
        self, download_chunk_request::Source, message_body::Content, request::Payload as In,
        response::Payload as Out, Method, Platform,
    },
    Client, HistoryTicket, MessageIssue, SecurityCenter, Status,
};
use std::{env, fs};

const SLOTS: [Platform; ripple_wire::MAX_ACTIVE_SESSIONS] = [
    Platform::Android,
    Platform::WindowsCli,
    Platform::WindowsDesktop,
    Platform::Web,
    Platform::LinuxDesktop,
    Platform::LinuxCli,
];

fn open(slot: Platform, device: &[u8]) -> Client {
    let ca = fs::read(env::var("RIPPLE_TEST_CA").unwrap()).unwrap();
    let port = env::var("RIPPLE_TEST_PORT").unwrap().parse().unwrap();
    Client::open("127.0.0.1", port, &ca, device, slot).unwrap()
}

fn login(role: &str, slot: Platform, device: &[u8]) -> Client {
    let mut client = open(slot, device);
    let email = env::var(format!("RIPPLE_TEST_{role}_EMAIL")).unwrap();
    let password = env::var(format!("RIPPLE_TEST_{role}_PASSWORD")).unwrap();
    assert!(email.ends_with("@example.test"));
    client.login(&email, password.as_bytes()).unwrap();
    client
}

fn send(client: &mut Client, peer: i32, op: &[u8], value: &str) -> Result<Out, Status> {
    client.direct(
        Method::SendMessage as i32,
        peer,
        op,
        value,
        &[],
        &[],
        false,
        0,
        0,
    )
}

fn history(client: &mut Client, peer: i32) -> Vec<rl::ChatMessage> {
    history_at(client, peer, 0)
}

fn history_at(client: &mut Client, peer: i32, around: i64) -> Vec<rl::ChatMessage> {
    let Out::GetHistory(page) = client
        .direct(
            Method::GetHistory as i32,
            peer,
            &[],
            "",
            &[],
            &[],
            false,
            around,
            0,
        )
        .unwrap()
    else {
        panic!("history missing")
    };
    page.messages
}

fn body(m: &rl::ChatMessage) -> &Content {
    m.body.as_ref().unwrap().content.as_ref().unwrap()
}

fn is_text(m: &rl::ChatMessage, value: &str) -> bool {
    matches!(body(m), Content::Text(text) if text.text == value)
}

fn file(m: &rl::ChatMessage) -> &rl::FileInfo {
    match body(m) {
        Content::Image(i) => i.image.as_ref().unwrap(),
        Content::File(f) => f,
        Content::Audio(a) => a.file.as_ref().unwrap(),
        _ => panic!("missing attachment"),
    }
}

fn download(client: &mut Client, m: &rl::ChatMessage) -> Result<Vec<u8>, Status> {
    let f = file(m);
    client.download(
        Source::Message(m.key.unwrap()),
        &f.file_id,
        &f.sha256,
        f.size_bytes as usize,
    )
}

fn request(target: &mut Client, source: Platform) -> HistoryTicket {
    let center = target.request_history(source as i32).unwrap();
    center
        .tickets
        .into_iter()
        .find(|t| t.source == source as i32 && t.target == center.platform && t.state == 1)
        .expect("pending transfer")
}

fn ticket(center: SecurityCenter, id: &str) -> HistoryTicket {
    center
        .tickets
        .into_iter()
        .find(|t| t.id == id)
        .expect("missing ticket")
}

fn finish(source: &mut Client, pending: &HistoryTicket, expected: i64) {
    let approved = source.review_history(pending, true).unwrap();
    let mut active = ticket(approved, &pending.id);
    assert_eq!(active.state, 2);
    for batch in 1..=3 {
        let next = source.continue_history(&active).unwrap();
        active = ticket(next, &pending.id);
        if active.state == 3 {
            assert!(batch > 1);
            assert_eq!(active.count, expected);
            assert!(matches!(
                source.continue_history(&active),
                Err(Status::PermissionDenied)
            ));
            return;
        }
        assert_eq!(active.state, 2);
        assert!(active.count <= 64 * batch);
    }
    panic!("history transfer did not finish")
}

fn grant_count(client: &mut Client, key: rl::MessageKey) -> usize {
    let Out::HistoryGrants(response) = client
        .call(In::HistoryGrants(rl::HistoryGrantsRequest {
            keys: vec![key],
        }))
        .unwrap()
    else {
        panic!("missing history grant response")
    };
    response.grants.len()
}

fn check_approval(clients: &mut [Client], outsider: &mut Client, device: &[u8], expected: i64) {
    let (source, rest) = clients.split_first_mut().unwrap();
    let target = &mut rest[3];
    assert!(matches!(
        target.request_history(Platform::LinuxDesktop as i32),
        Err(Status::Invalid)
    ));
    let denied = request(target, Platform::Android);
    target
        .call(In::RequestHistory(rl::RequestHistoryRequest {
            source_key: denied.raw.source_key.clone(),
            ticket: denied.raw.ticket.clone(),
        }))
        .unwrap();
    assert_eq!(target.security_center().unwrap().tickets.len(), 1);
    let source_copy = ticket(source.security_center().unwrap(), &denied.id);
    assert!(!denied.code.is_empty() && denied.code == source_copy.code);
    let wire = || {
        In::ReviewHistory(rl::ReviewHistoryRequest {
            ticket: denied.raw.ticket.clone(),
            approve: true,
        })
    };
    assert!(matches!(target.call(wire()), Err(Status::PermissionDenied)));
    assert!(matches!(
        outsider.call(wire()),
        Err(Status::PermissionDenied)
    ));
    let mut wrong = source_copy.clone();
    wrong.code.clear();
    assert!(source.review_history(&wrong, true).is_err());
    assert!(matches!(
        source.continue_history(&source_copy),
        Err(Status::PermissionDenied)
    ));
    assert!(matches!(
        source.call(In::HistoryBatch(rl::HistoryBatchRequest {
            ticket: denied.raw.ticket.clone(),
        })),
        Err(Status::PermissionDenied)
    ));
    for _ in 0..2 {
        assert_eq!(
            ticket(
                source.review_history(&source_copy, false).unwrap(),
                &denied.id
            )
            .state,
            4
        );
    }
    assert!(source.review_history(&source_copy, true).is_err());
    let canceled = request(target, Platform::Android);
    target.review_history(&canceled, false).unwrap();
    assert!(source.review_history(&canceled, true).is_err());

    let pending = request(target, Platform::Android);
    assert_ne!(pending.id, denied.id);
    let active = ticket(source.review_history(&pending, true).unwrap(), &pending.id);
    assert!(matches!(
        target.call(In::HistoryBatch(rl::HistoryBatchRequest {
            ticket: active.raw.ticket.clone(),
        })),
        Err(Status::PermissionDenied)
    ));
    // An interrupted export must wait for renewed consent even on the original source.
    let mut resumed = open(Platform::Android, device);
    resumed.set_device_secret(source.device_secret()).unwrap();
    resumed.resume(source.token(false)).unwrap();
    *source = resumed;
    assert!(matches!(
        source.continue_history(&active),
        Err(Status::PermissionDenied)
    ));
    finish(source, &active, expected);
    assert_eq!(
        ticket(target.security_center().unwrap(), &pending.id).state,
        3
    );
}

#[test]
#[ignore = "Run through tools/check_private.py with isolated MySQL and simulated email"]
fn private_messages() {
    let mut first = SLOTS.map(|slot| login("A", slot, &operation()));
    let device = operation();
    let mut second = SLOTS.map(|slot| login("B", slot, &device));
    let a = first[0].user_id();
    let b = second[0].user_id();
    assert_eq!(first[0].security_center().unwrap().devices.len(), 6);
    assert_eq!(second[0].security_center().unwrap().devices.len(), 6);
    let web = SLOTS
        .iter()
        .position(|slot| *slot == Platform::Web)
        .unwrap();
    assert_eq!(second[web].watch_calls(true), Err(Status::PermissionDenied));
    let browser_access = second[web].token(false).to_vec();
    let browser_refresh = second[web].token(true).to_vec();
    assert_eq!(
        open(Platform::LinuxDesktop, &device).resume(&browser_access),
        Err(Status::Rejected)
    );
    assert_eq!(
        open(Platform::WindowsCli, &device).refresh(&browser_refresh, &operation()),
        Err(Status::Rejected)
    );
    let mut browser = open(Platform::Web, &device);
    browser
        .set_device_secret(second[web].device_secret())
        .unwrap();
    browser.resume(&browser_access).unwrap();
    browser.refresh(&browser_refresh, &operation()).unwrap();
    second[web] = browser;
    let draft = "🌊".repeat(4096);
    let Out::SyncDialogs(reply) = first[0].dialogs(b, 0, Some(&draft), 0, 0, -2).unwrap() else {
        panic!()
    };
    assert_eq!(reply.dialogs[0].draft, draft);
    let Out::SyncDialogs(page) = first[web].dialogs(0, 0, None, 0, 0, -2).unwrap() else {
        panic!()
    };
    assert!(page.dialogs.iter().any(|d| d.draft == draft));
    let Out::SyncDialogs(page) = second[3].dialogs(0, 0, None, 0, 0, -2).unwrap() else {
        panic!()
    };
    assert!(page.dialogs.iter().all(|d| d.draft.is_empty()));
    for (i, endpoint) in first.iter_mut().enumerate() {
        let op = operation();
        let value = format!("private 🌊\n{i}");
        let original = send(endpoint, b, &op, &value).unwrap();
        assert_eq!(send(endpoint, b, &op, &value).unwrap(), original);
        assert_eq!(send(endpoint, b, &op, "changed"), Err(Status::Invalid));
        let messages = history(&mut second[i], a);
        assert_eq!(messages.len(), i + 1);
        assert!(is_text(messages.last().unwrap(), &value));
    }
    let jpeg = fs::read(env::var("RIPPLE_TEST_JPEG").unwrap()).unwrap();
    let audio = vec![31; 65537];
    let video = vec![72; 132145];
    for (i, (data, mime, w, h, duration)) in [
        (&jpeg, "image/jpeg", 1, 1, 0),
        (&audio, "audio/wav", 0, 0, 1234),
        (&video, "video/mp4", 0, 0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let op = operation();
        for _ in 0..2 {
            second[i]
                .send_media(a, &op, data, mime, w, h, duration)
                .unwrap();
        }
    }
    let mut previous = Vec::new();
    for (clients, peer) in [(&mut first, b), (&mut second, a)] {
        for endpoint in clients {
            let messages = history(endpoint, peer);
            assert_eq!(messages.len(), SLOTS.len() + 3);
            assert!(is_text(&messages[0], "private 🌊\n0"));
            for (m, expected) in messages[SLOTS.len()..].iter().zip([&jpeg, &audio, &video]) {
                assert!(download(endpoint, m).unwrap() == *expected);
            }
            let Out::ListConversations(list) = endpoint
                .direct(
                    Method::ListConversations as i32,
                    0,
                    &[],
                    "",
                    &[],
                    &[],
                    false,
                    0,
                    0,
                )
                .unwrap()
            else {
                panic!()
            };
            assert!(list.conversations.iter().any(|row| row
                .last_message
                .as_ref()
                .is_some_and(|m| matches!(body(m), Content::File(_)))));
            previous = messages;
        }
    }
    // A resumed session recovers the encrypted file key from history without a warm cache.
    let mut restored = open(Platform::LinuxDesktop, &device);
    restored
        .set_device_secret(second[4].device_secret())
        .unwrap();
    restored.resume(second[4].token(false)).unwrap();
    let audio_message = &previous[SLOTS.len() + 1];
    assert!(download(&mut restored, audio_message).unwrap() == audio);
    drop(restored);
    // Force at least two bounded batches and retain both text and media in the first one.
    const OLD_COUNT: i64 = 66;
    for n in previous.len()..OLD_COUNT as usize {
        send(
            &mut first[0],
            b,
            &operation(),
            &format!("before replacement {n}"),
        )
        .unwrap();
    }
    // A fresh login with the same device identifier must still have a different key.
    second[4] = login("B", Platform::LinuxDesktop, &device);
    let replacement = &mut second[4];
    let locked = history(replacement, a);
    assert!(!locked.is_empty());
    assert!(locked
        .iter()
        .all(|m| replacement.message_issues().get(m) == Some(MessageIssue::MissingKey)));
    assert_eq!(
        download(replacement, audio_message),
        Err(Status::PermissionDenied)
    );
    send(&mut first[0], b, &operation(), "after replacement").unwrap();
    assert!(is_text(
        history(replacement, a).last().unwrap(),
        "after replacement"
    ));
    send(replacement, a, &operation(), "acknowledged").unwrap();
    assert!(is_text(
        history(&mut first[4], b).last().unwrap(),
        "acknowledged"
    ));
    let stale = request(&mut second[web], Platform::Android);
    let old_browser_access = second[web].token(false).to_vec();
    second[web] = login("B", Platform::Web, &device);
    assert_eq!(
        open(Platform::Web, &device).resume(&old_browser_access),
        Err(Status::Rejected)
    );
    assert_eq!(
        ticket(second[0].security_center().unwrap(), &stale.id).state,
        5
    );
    assert!(second[0].review_history(&stale, true).is_err());
    assert!(second[web].security_center().unwrap().tickets.is_empty());
    let locked = history(&mut second[web], a);
    assert!(!locked.is_empty());
    assert!(locked
        .iter()
        .all(|m| second[web].message_issues().get(m) == Some(MessageIssue::MissingKey)));
    assert!(is_text(
        history(&mut second[4], a).last().unwrap(),
        "acknowledged"
    ));
    check_approval(&mut second, &mut first[0], &device, OLD_COUNT);
    let oldest = previous[0].key.unwrap();
    assert_eq!(grant_count(&mut second[4], oldest), 1);
    assert_eq!(grant_count(&mut second[web], oldest), 0);
    assert_eq!(grant_count(&mut first[0], oldest), 0);
    let page = history_at(&mut second[4], a, oldest.message_id);
    assert!(is_text(&page[0], "private 🌊\n0"));
    assert!(page
        .iter()
        .all(|m| second[4].message_issues().get(m).is_none()));
    let mut cold = open(Platform::LinuxDesktop, &device);
    cold.set_device_secret(second[4].device_secret()).unwrap();
    cold.resume(second[4].token(false)).unwrap();
    for (m, expected) in previous[SLOTS.len()..].iter().zip([&jpeg, &audio, &video]) {
        assert!(download(&mut cold, m).unwrap() == *expected);
    }
    drop(cold);
    // A recovered login may later authorize another device, without exporting its private key.
    let chained = request(&mut second[web], Platform::LinuxDesktop);
    finish(&mut second[4], &chained, OLD_COUNT + 2);
    assert!(is_text(
        &history_at(&mut second[web], a, oldest.message_id)[0],
        "private 🌊\n0"
    ));
    second[4]
        .direct(
            Method::DeleteMessages as i32,
            a,
            &operation(),
            "",
            &[],
            &[oldest.message_id],
            false,
            0,
            0,
        )
        .unwrap();
    assert_eq!(grant_count(&mut second[web], oldest), 0);
    assert!(is_text(
        &history_at(&mut first[0], b, oldest.message_id)[0],
        "private 🌊\n0"
    ));
    let revoked = request(&mut second[5], Platform::Android);
    second[0].logout().unwrap();
    assert!(second[0].device_secret().is_empty());
    assert_eq!(
        ticket(second[5].security_center().unwrap(), &revoked.id).state,
        5
    );
    for endpoint in &mut second[1..] {
        endpoint.logout().unwrap();
        assert!(endpoint.device_secret().is_empty());
    }
    let op = operation();
    assert_eq!(
        send(&mut first[0], b, &op, "retry"),
        Err(Status::PeerOffline)
    );
    assert_eq!(
        first[0].send_media(b, &operation(), &jpeg, "image/jpeg", 1, 1, 0),
        Err(Status::PeerOffline)
    );
    let mut peer = login("B", Platform::Android, &device);
    send(&mut first[0], b, &op, "retry").unwrap();
    assert!(is_text(history(&mut peer, a).last().unwrap(), "retry"));
    // This login is new and has no prior private keys. Replay the full log, including
    // withdrawals and old receipts, without treating undecryptable rows as gaps.
    let state =
        std::path::PathBuf::from(env::var("RIPPLE_TEST_CA").unwrap()).with_extension("state");
    peer.configure_delivery(&state).unwrap();
    peer.poll_current().unwrap();
    let access = peer.token(false).to_vec();
    let secret = peer.device_secret().to_vec();
    let text_op = operation();
    let file_op = operation();
    let Out::SendMessage(accepted) = send(&mut peer, a, &text_op, "queued round trip").unwrap()
    else {
        panic!()
    };
    assert_eq!(accepted.state(), rl::SendState::Accepted);
    assert!(accepted.key.is_none() && accepted.created_at == 0);
    peer.send_media(a, &file_op, &jpeg, "image/jpeg", 1, 1, 0)
        .unwrap();
    drop(peer);
    let mut resumed = open(Platform::Android, &device);
    resumed.set_device_secret(&secret).unwrap();
    resumed.resume(&access).unwrap();
    resumed.configure_delivery(&state).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        resumed.poll_current().unwrap();
        let entries = resumed.delivery_records(a).unwrap();
        assert_eq!(entries.len(), 2);
        if entries
            .iter()
            .all(|entry| entry.state == rl::SendState::Sent)
        {
            assert!(entries[0].message_id > 0 && entries[0].message_id < entries[1].message_id);
            assert_eq!(entries[0].operation, text_op);
            assert_eq!(entries[1].operation, file_op);
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let Out::SendMessage(sent) = send(&mut resumed, a, &text_op, "queued round trip").unwrap()
    else {
        panic!()
    };
    assert_eq!(sent.state(), rl::SendState::Sent);
    let peer_history = history(&mut first[0], b);
    assert_eq!(
        peer_history
            .iter()
            .filter(|m| m.client_message_id == text_op)
            .count(),
        1
    );
    assert!(
        download(
            &mut first[0],
            peer_history
                .iter()
                .find(|m| m.client_message_id == file_op)
                .unwrap()
        )
        .unwrap()
            == jpeg
    );
    for op in [text_op, file_op] {
        resumed.acknowledge_delivery(&op).unwrap();
    }
    assert!(resumed.delivery_records(a).unwrap().is_empty());
}
