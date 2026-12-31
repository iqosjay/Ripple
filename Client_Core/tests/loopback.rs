use ripple_client_core::{
    operation,
    rl::{self, response::Payload as Out, Method, Platform},
    Client, Status,
};
use std::{env, fs};

fn decode(name: &str) -> Vec<u8> {
    let s = env::var(name).unwrap();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
#[ignore = "Run with tools/check_desktop.py and a dedicated loopback test database"]
fn independent_sessions() {
    let ca = fs::read(env::var("RIPPLE_TEST_CA").unwrap()).unwrap();
    let port = env::var("RIPPLE_TEST_PORT").unwrap().parse().unwrap();
    let device = operation();
    let open = |device: &[u8], slot| Client::open("127.0.0.1", port, &ca, device, slot).unwrap();
    let mut android = open(&decode("RIPPLE_TEST_DEVICE"), Platform::Android);
    android.resume(&decode("RIPPLE_TEST_ACCESS")).unwrap();
    let email = env::var("RIPPLE_TEST_EMAIL").unwrap();
    assert!(email.ends_with("@example.test"));
    let password = env::var("RIPPLE_TEST_PASSWORD").unwrap();
    let mut desktop = open(&device, Platform::WindowsDesktop);
    desktop.login(&email, password.as_bytes()).unwrap();
    let uid = desktop.user_id();
    assert_eq!(uid, android.user_id());
    let mut linux = open(&device, Platform::LinuxCli);
    linux.login(&email, password.as_bytes()).unwrap();
    assert_eq!(linux.user_id(), uid);
    assert_eq!(linux.watch_calls(true), Err(Status::PermissionDenied));
    // An identical device UUID must not make credentials portable across platforms.
    let linux_access = linux.token(false).to_vec();
    for other in [Platform::WindowsCli, Platform::LinuxDesktop, Platform::Web] {
        assert_eq!(
            open(&device, other).resume(&linux_access),
            Err(Status::Rejected)
        );
    }
    let mut linux_desktop = open(&device, Platform::LinuxDesktop);
    linux_desktop.login(&email, password.as_bytes()).unwrap();
    assert_eq!(linux_desktop.user_id(), uid);
    assert_eq!(
        linux_desktop.watch_calls(true),
        Err(Status::PermissionDenied)
    );
    let gui_access = linux_desktop.token(false).to_vec();
    let gui_refresh = linux_desktop.token(true).to_vec();
    let gui_key = linux_desktop.device_secret().to_vec();
    drop(linux_desktop);
    let mut linux_desktop = open(&device, Platform::LinuxDesktop);
    linux_desktop.set_device_secret(&gui_key).unwrap();
    linux_desktop.resume(&gui_access).unwrap();
    assert_eq!(
        open(&device, Platform::LinuxCli).resume(&gui_access),
        Err(Status::Rejected)
    );
    assert_eq!(
        open(&device, Platform::LinuxCli).refresh(&gui_refresh, &operation()),
        Err(Status::Rejected)
    );
    let access = desktop.token(false).to_vec();
    let refresh = desktop.token(true).to_vec();
    let desktop_key = desktop.device_secret().to_vec();
    drop(desktop);
    let mut desktop = open(&device, Platform::WindowsDesktop);
    desktop.set_device_secret(&desktop_key).unwrap();
    desktop.resume(&access).unwrap();
    assert!(desktop.token(false).is_empty() && desktop.token(true).is_empty());
    let state =
        std::path::PathBuf::from(env::var("RIPPLE_TEST_CA").unwrap()).with_extension("state");
    desktop.configure_delivery(&state).unwrap();
    desktop.poll_current().unwrap();
    desktop
        .contacts(Method::ListContacts as i32, 0, &[], false)
        .unwrap();
    android
        .contacts(Method::ListContacts as i32, 0, &[], false)
        .unwrap();
    assert_eq!(desktop.account_email(), email);
    assert_eq!(android.account_email(), email);
    let op = operation();
    let bio = "涟音 🌊";
    let saved = desktop
        .update_profile(&op, None, None, Some(bio), Some("  custom  "))
        .unwrap();
    assert_eq!(saved.bio, bio);
    assert_eq!(saved.gender, "custom");
    assert_eq!(
        desktop
            .update_profile(&op, None, None, Some(bio), Some("  custom  "))
            .unwrap(),
        saved
    );
    assert_eq!(
        android
            .lookup_user(&format!(" {} ", email.to_ascii_uppercase()))
            .unwrap(),
        saved
    );
    assert_eq!(android.lookup_user(&uid.to_string()).unwrap(), saved);
    assert!(matches!(
        android.lookup_user("absent@example.test"),
        Err(Status::NotFound)
    ));
    let data = fs::read(env::var("RIPPLE_TEST_JPEG").unwrap()).unwrap();
    let avatar = desktop
        .update_profile(&operation(), Some("Desktop QA"), Some(&data), None, None)
        .unwrap()
        .avatar
        .unwrap();
    assert_eq!(
        android.find_user(uid).unwrap().avatar_file_id,
        avatar.file_id
    );
    assert_eq!(
        desktop
            .download(
                rl::download_chunk_request::Source::UserId(uid),
                &avatar.file_id,
                &avatar.sha256,
                data.len()
            )
            .unwrap(),
        data
    );
    assert_eq!(android.find_user(uid).unwrap().bio, bio);
    let cleared = android
        .update_profile(&operation(), None, None, Some(""), Some(""))
        .unwrap();
    assert!(cleared.bio.is_empty() && cleared.gender.is_empty());
    assert_eq!(cleared.nickname, "Desktop QA");
    assert_eq!(cleared.avatar_file_id, avatar.file_id);
    assert_eq!(desktop.lookup_user(&email).unwrap(), cleared);
    let Out::SyncDialogs(patch) = desktop
        .dialogs(1, 0, Some("Desktop draft"), 1, 1, -2)
        .unwrap()
    else {
        panic!()
    };
    assert!(!patch.conflict && patch.dialogs[0].pinned);
    let (mut inbox, mut profile) = (false, false);
    for _ in 0..12 {
        android.await_current(750).unwrap();
        inbox |= android.take_inbox_change();
        let changes = android.take_profile_changes();
        profile |= changes
            .revisions
            .get(&uid)
            .is_some_and(|revision| *revision >= saved.revision);
        if inbox && profile {
            break;
        }
    }
    assert!(
        inbox && profile,
        "both the inbox and profile subscriptions must reach Android"
    );
    let Out::SyncDialogs(snapshot) = android.dialogs(0, 0, None, 0, 0, -2).unwrap() else {
        panic!()
    };
    assert_eq!(snapshot.dialogs, patch.dialogs);
    desktop
        .direct(
            Method::SendMessage as i32,
            1,
            &operation(),
            "/echo echo",
            &[],
            &[],
            false,
            0,
            0,
        )
        .unwrap();
    desktop
        .send_media(1, &operation(), &data, "image/jpeg", 1, 1, 0)
        .unwrap();
    let Out::GetHistory(h) = android
        .direct(Method::GetHistory as i32, 1, &[], "", &[], &[], false, 0, 0)
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(h.messages.len(), 4);
    desktop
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
        .unwrap();
    let Out::CreateGroup(created) = desktop
        .group(
            Method::CreateGroup as i32,
            0,
            &operation(),
            "Team",
            &[],
            "Group",
            &[],
            0,
            0,
        )
        .unwrap()
    else {
        panic!()
    };
    let gid = created.group.unwrap().group_id;
    desktop
        .group(
            Method::SendMessage as i32,
            gid,
            &operation(),
            "sync",
            &[],
            "",
            &[],
            0,
            0,
        )
        .unwrap();
    // Exercise both sides of the signed room key across two independent platform sessions.
    let photo = operation();
    for _ in 0..2 {
        desktop
            .send_media(-gid, &photo, &data, "image/jpeg", 1, 1, 0)
            .unwrap();
    }
    let Out::GetHistory(history) = android
        .group(Method::GetHistory as i32, gid, &[], "", &[], "", &[], 0, 0)
        .unwrap()
    else {
        panic!()
    };
    let mut matches = history
        .messages
        .into_iter()
        .filter(|message| message.client_message_id == photo);
    let message = matches.next().unwrap();
    assert!(matches.next().is_none());
    let key = message.key.unwrap();
    assert_eq!(key.conversation_id, i64::from(gid));
    let Some(rl::message_body::Content::Image(image)) = message.body.unwrap().content else {
        panic!("group history must include the media descriptor")
    };
    let file = image.image.unwrap();
    assert_eq!(
        android
            .download(
                rl::download_chunk_request::Source::Message(key),
                &file.file_id,
                &file.sha256,
                data.len()
            )
            .unwrap(),
        data
    );
    for method in [Method::ListGroups, Method::ListMembers, Method::GetGroup] {
        android
            .group(method as i32, gid, &[], "", &[], "", &[], 0, 0)
            .unwrap();
    }
    drop(desktop);
    let mut desktop = open(&device, Platform::WindowsDesktop);
    desktop.set_device_secret(&desktop_key).unwrap();
    desktop.refresh(&refresh, &operation()).unwrap();
    let old = desktop.token(false).to_vec();
    let mut replacement = open(&operation(), Platform::WindowsDesktop);
    replacement.login(&email, password.as_bytes()).unwrap();
    let mut stale = open(&device, Platform::WindowsDesktop);
    assert_eq!(stale.resume(&old), Err(Status::Rejected));
    replacement.logout().unwrap();
    assert_eq!(linux.find_user(uid).unwrap().user_id, uid);
    let mut next_linux = open(&operation(), Platform::LinuxCli);
    next_linux.login(&email, password.as_bytes()).unwrap();
    let mut stale_linux = open(&device, Platform::LinuxCli);
    assert_eq!(stale_linux.resume(&linux_access), Err(Status::Rejected));
    assert_eq!(linux_desktop.find_user(uid).unwrap().user_id, uid);
    drop(linux_desktop);
    let mut linux_desktop = open(&device, Platform::LinuxDesktop);
    linux_desktop.set_device_secret(&gui_key).unwrap();
    linux_desktop.refresh(&gui_refresh, &operation()).unwrap();
    let old_gui_access = linux_desktop.token(false).to_vec();
    let mut next_gui = open(&operation(), Platform::LinuxDesktop);
    next_gui.login(&email, password.as_bytes()).unwrap();
    let mut stale_gui = open(&device, Platform::LinuxDesktop);
    assert_eq!(stale_gui.resume(&old_gui_access), Err(Status::Rejected));
    next_gui.logout().unwrap();
    assert_eq!(next_linux.find_user(uid).unwrap().user_id, uid);
    next_linux.logout().unwrap();
    assert_eq!(android.find_user(uid).unwrap().user_id, uid);
}
