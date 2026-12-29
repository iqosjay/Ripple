use ripple_client_core::{
    operation,
    rl::{
        self, download_chunk_request::Source, message_body::Content, response::Payload as Out,
        Method, Platform,
    },
    Client, Status,
};
use std::{env, fs};

const SLOTS: [Platform; ripple_wire::MAX_ACTIVE_SESSIONS] = [
    Platform::Android,
    Platform::WindowsCli,
    Platform::WindowsDesktop,
    Platform::Web,
    Platform::LinuxDesktop,
];

fn open(slot: Platform, device: &[u8]) -> Client {
    let ca = fs::read(env::var("RIPPLE_TEST_CA").unwrap()).unwrap();
    let port = env::var("RIPPLE_TEST_PORT").unwrap().parse().unwrap();
    Client::open("127.0.0.1", port, &ca, device, slot).unwrap()
}

fn try_login(role: &str, slot: Platform, device: &[u8]) -> Result<Client, Status> {
    let mut client = open(slot, device);
    let email = env::var(format!("RIPPLE_TEST_{role}_EMAIL")).unwrap();
    let password = env::var(format!("RIPPLE_TEST_{role}_PASSWORD")).unwrap();
    assert!(email.ends_with("@example.test"));
    client.login(&email, password.as_bytes())?;
    Ok(client)
}

fn login(role: &str, slot: Platform, device: &[u8]) -> Client {
    try_login(role, slot, device).unwrap()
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
    let Out::GetHistory(page) = client
        .direct(
            Method::GetHistory as i32,
            peer,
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

#[test]
#[ignore = "Run through tools/check_private.py with isolated MySQL and simulated email"]
fn private_messages() {
    let mut first = SLOTS.map(|slot| login("A", slot, &operation()));
    let device = operation();
    let mut second = SLOTS.map(|slot| login("B", slot, &device));
    let a = first[0].user_id();
    let b = second[0].user_id();
    assert!(matches!(
        try_login("A", Platform::LinuxCli, &operation()),
        Err(Status::PermissionDenied)
    ));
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
    // A fresh login with the same device identifier must still have a different key.
    second[4] = login("B", Platform::LinuxDesktop, &device);
    let replacement = &mut second[4];
    assert!(history(replacement, a)
        .iter()
        .all(|m| is_text(m, "此设备没有这条消息的密钥")));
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
    let old_browser_access = second[web].token(false).to_vec();
    second[web] = login("B", Platform::Web, &device);
    assert_eq!(
        open(Platform::Web, &device).resume(&old_browser_access),
        Err(Status::Rejected)
    );
    assert!(history(&mut second[web], a)
        .iter()
        .all(|m| is_text(m, "此设备没有这条消息的密钥")));
    assert!(is_text(
        history(&mut second[4], a).last().unwrap(),
        "acknowledged"
    ));
    for endpoint in &mut second {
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
}
