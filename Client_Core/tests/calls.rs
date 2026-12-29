//! TLS loopback with three disposable email accounts and two platforms on the callee.
use ripple_client_core::{
    operation,
    rl::{
        self, call_event::Update, response::Payload as Out, signal::Content, CallKind, CallState,
        Method, Platform,
    },
    Client, Status,
};
use std::{env, fs};

fn login(role: &str, platform: Platform) -> Client {
    let ca = fs::read(env::var("RIPPLE_TEST_CA").unwrap()).unwrap();
    let port = env::var("RIPPLE_TEST_PORT").unwrap().parse().unwrap();
    let mut client = Client::open("127.0.0.1", port, &ca, &operation(), platform).unwrap();
    let address = env::var(format!("RIPPLE_TEST_{role}_EMAIL")).unwrap();
    let password = env::var(format!("RIPPLE_TEST_{role}_PASSWORD")).unwrap();
    assert!(address.ends_with("@example.test"));
    client.login(&address, password.as_bytes()).unwrap();
    client
}

fn receive(client: &mut Client, peer: i32, id: &[u8], kind: CallKind, update: Update) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let event = loop {
        if let Some(event) = client.take_call_event() {
            break event;
        }
        // Membership, profile and signaling events share one transport.
        client.take_profile_changes();
        client.take_inbox_change();
        client.take_group_change();
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        assert!(!remaining.is_zero(), "Missing call event");
        client
            .await_updates(0, remaining.as_millis().max(1) as i32)
            .unwrap();
    };
    assert_eq!(event.call_id, id);
    assert_eq!(event.peer_id, peer);
    assert_eq!(event.kind(), kind);
    assert_eq!(event.update, Some(update));
}

fn state(value: CallState) -> Update {
    Update::State(value as i32)
}

fn signal(id: &[u8], sequence: u64, content: Content) -> rl::Signal {
    rl::Signal {
        call_id: id.to_vec(),
        sequence,
        content: Some(content),
    }
}

#[test]
#[ignore = "Use tools/check_calls.py with a disposable TLS server, offline mail and private MySQL"]
fn android_desktop_call_flow() {
    use CallKind::{Video, Voice};
    use CallState::{Accepted, Ended, Ringing};
    let mut phone = login("CALLER", Platform::Android);
    let mut pc = login("CALLEE", Platform::WindowsDesktop);
    let mut other = login("CALLEE", Platform::Android);
    let mut stranger = login("STRANGER", Platform::Android);
    let caller = phone.user_id();
    let callee = pc.user_id();
    assert_eq!(other.user_id(), callee);
    assert_ne!(caller, callee);
    phone.watch_calls(true).unwrap();
    stranger.watch_calls(true).unwrap();
    let id = operation();
    assert_eq!(
        phone.start_call(&id, callee, Video),
        Err(Status::PermissionDenied)
    );
    let Out::RequestContact(request) = phone
        .contacts(
            Method::RequestContact as i32,
            i64::from(callee),
            &operation(),
            false,
        )
        .unwrap()
    else {
        panic!("Missing friend request")
    };
    assert_eq!(
        phone.set_contact_remark(callee, "Pending"),
        Err(Status::PermissionDenied)
    );
    assert_eq!(
        phone.start_call(&id, callee, Video),
        Err(Status::PermissionDenied)
    );
    pc.contacts(
        Method::DecideContact as i32,
        request.contact.unwrap().application_id,
        &operation(),
        true,
    )
    .unwrap();
    assert_eq!(
        phone.start_call(&id, callee, Video),
        Err(Status::PeerOffline)
    );
    pc.watch_calls(true).unwrap();
    pc.watch_calls(false).unwrap();
    pc.watch_calls(false).unwrap();
    assert_eq!(
        pc.start_call(&operation(), caller, Voice),
        Err(Status::PermissionDenied)
    );
    assert_eq!(
        phone.start_call(&id, callee, Video),
        Err(Status::PeerOffline)
    );
    pc.watch_calls(true).unwrap();
    other.watch_calls(true).unwrap();
    assert_eq!(phone.start_call(&id, callee, Video).unwrap(), Ringing);
    receive(&mut pc, caller, &id, Video, state(Ringing));
    receive(&mut other, caller, &id, Video, state(Ringing));
    assert_eq!(
        stranger.change_call(&id, &operation(), Accepted),
        Err(Status::PermissionDenied)
    );
    assert_eq!(
        other.start_call(&operation(), caller, Voice),
        Err(Status::CallBusy)
    );
    assert_eq!(
        pc.change_call(&id, &operation(), Accepted).unwrap(),
        Accepted
    );
    receive(&mut phone, callee, &id, Video, state(Accepted));
    receive(&mut other, caller, &id, Video, state(Ended));
    assert!(other.change_call(&id, &operation(), Accepted).is_err());
    let sender = phone.take_call_ice(&id).unwrap();
    let receiver = pc.take_call_ice(&id).unwrap();
    assert!(sender.username != receiver.username && sender.credential != receiver.credential);
    assert_eq!(sender.urls.len(), 2);
    assert!(phone.take_call_ice(&id).is_none() && other.take_call_ice(&id).is_none());
    let offer = signal(
        &id,
        1,
        Content::OfferSdp("v=0\r\ns=Loopback offer\r\n".into()),
    );
    let answer = signal(
        &id,
        1,
        Content::AnswerSdp("v=0\r\ns=Loopback answer\r\n".into()),
    );
    let ice = signal(
        &id,
        2,
        Content::Candidate(rl::IceCandidate {
            candidate: "candidate:1 1 udp 100 192.0.2.1 12345 typ host".into(),
            sdp_mid: "video".into(),
            sdp_mline_index: Some(0),
        }),
    );
    assert_eq!(
        stranger.send_signal(offer.clone()),
        Err(Status::PermissionDenied)
    );
    assert!(other.send_signal(answer.clone()).is_err());
    assert_eq!(phone.send_signal(ice.clone()), Err(Status::Invalid));
    phone.send_signal(offer.clone()).unwrap();
    phone.send_signal(ice.clone()).unwrap();
    receive(&mut pc, caller, &id, Video, Update::Signal(offer));
    receive(&mut pc, caller, &id, Video, Update::Signal(ice.clone()));
    pc.send_signal(answer.clone()).unwrap();
    pc.send_signal(ice.clone()).unwrap();
    receive(&mut phone, callee, &id, Video, Update::Signal(answer));
    receive(&mut phone, callee, &id, Video, Update::Signal(ice));
    std::thread::sleep(std::time::Duration::from_millis(40));
    let hangup = operation();
    assert_eq!(pc.change_call(&id, &hangup, Ended).unwrap(), Ended);
    assert_eq!(pc.change_call(&id, &hangup, Ended).unwrap(), Ended);
    receive(&mut phone, callee, &id, Video, state(Ended));
    for excluded in [&mut other, &mut stranger] {
        excluded.await_updates(0, 100).unwrap();
        assert!(excluded.take_call_event().is_none());
    }

    // The metadata is shared by both accounts. An unselected device cannot add a second record.
    let video = history(&mut phone, callee, 1).remove(0);
    assert_eq!(video.sender_id, caller);
    assert_eq!(video.client_message_id, id);
    let Some(rl::message_body::Content::Call(record)) =
        video.body.as_ref().unwrap().content.as_ref()
    else {
        panic!("Missing call metadata")
    };
    assert_eq!(record.kind(), Video);
    assert_eq!(record.result(), Ended);
    assert_eq!(record.call_id, id);
    assert!(record.duration_ms >= 30);
    for viewer in [&mut pc, &mut other] {
        let incoming = history(viewer, caller, 1).remove(0);
        assert_eq!(incoming.body, video.body);
        assert_eq!(incoming.key, video.key);
        assert!(incoming.my_receipt.unwrap().read_at.is_some());
        let Out::ListConversations(inbox) = viewer
            .direct(
                Method::ListConversations as i32,
                caller,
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
            panic!("Missing inbox")
        };
        assert_eq!(inbox.conversations[0].unread_count, 0);
        assert_eq!(
            inbox.conversations[0].last_message.as_ref().unwrap().body,
            video.body
        );
    }
    private_remarks(&mut phone, &mut pc, &mut other);
    let disabled = operation();
    pc.start_call(&disabled, caller, Voice).unwrap();
    receive(&mut phone, callee, &disabled, Voice, state(Ringing));
    phone
        .change_call(&disabled, &operation(), Accepted)
        .unwrap();
    receive(&mut pc, caller, &disabled, Voice, state(Accepted));
    phone.watch_calls(false).unwrap();
    receive(&mut pc, caller, &disabled, Voice, state(Ended));
    assert_eq!(
        history(&mut phone, callee, 2)[1].client_message_id,
        disabled
    );
    assert_eq!(
        pc.start_call(&operation(), caller, Voice),
        Err(Status::PeerOffline)
    );
    phone.watch_calls(true).unwrap();
    let voice = operation();
    assert_eq!(pc.start_call(&voice, caller, Voice).unwrap(), Ringing);
    receive(&mut phone, callee, &voice, Voice, state(Ringing));
    phone.change_call(&voice, &operation(), Accepted).unwrap();
    receive(&mut pc, caller, &voice, Voice, state(Accepted));
    drop(phone);
    receive(&mut pc, caller, &voice, Voice, state(Ended));
    let records = history(&mut pc, caller, 3);
    assert_eq!(records[2].client_message_id, voice);
    assert_eq!(records[2].sender_id, callee);
    assert_eq!(
        pc.start_call(&operation(), caller, Voice),
        Err(Status::PeerOffline)
    );
}

fn history(client: &mut Client, peer: i32, expected: usize) -> Vec<rl::ChatMessage> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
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
            panic!("Missing history")
        };
        if page.messages.len() >= expected {
            assert_eq!(page.messages.len(), expected);
            return page.messages;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Missing terminal call"
        );
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

fn contact(client: &mut Client, peer: i32) -> rl::Contact {
    let Out::ListContacts(page) = client
        .contacts(Method::ListContacts as i32, 0, &[], false)
        .unwrap()
    else {
        panic!("Missing contact list")
    };
    page.contacts
        .into_iter()
        .find(|c| c.peer.as_ref().is_some_and(|user| user.user_id == peer))
        .unwrap()
}

fn private_remarks(phone: &mut Client, pc: &mut Client, other: &mut Client) {
    use rl::request::Payload as Input;
    let applicant = phone.user_id();
    let target = pc.user_id();
    let original = contact(phone, target);
    let peer = contact(other, applicant);
    assert!(original.remark.is_empty() && peer.remark.is_empty());
    let note = "朋友 🌊";
    pc.set_contact_remark(applicant, &format!("  {note} "))
        .unwrap();
    other.await_updates(0, 3000).unwrap();
    assert!(other.take_inbox_change());
    let refreshed = contact(other, applicant);
    assert_eq!(refreshed.remark, note);
    assert_eq!(refreshed.peer, peer.peer);
    assert_eq!(refreshed.updated_at, peer.updated_at);
    assert_eq!(other.find_user(applicant).unwrap(), peer.peer.unwrap());
    phone.await_updates(0, 120).unwrap();
    assert!(!phone.take_inbox_change());
    assert_eq!(contact(phone, target), original);
    // An identical assignment must not cause another notification.
    pc.set_contact_remark(applicant, note).unwrap();
    other.await_updates(0, 120).unwrap();
    assert!(!other.take_inbox_change());
    phone.set_contact_remark(target, "Private").unwrap();
    assert_eq!(contact(phone, target).remark, "Private");
    assert_eq!(contact(pc, applicant), refreshed);
    other.set_contact_remark(applicant, "").unwrap();
    pc.await_updates(0, 3000).unwrap();
    assert!(pc.take_inbox_change());
    assert!(contact(pc, applicant).remark.is_empty());
    assert_eq!(contact(phone, target).remark, "Private");
    // Exercise server-side validation directly, bypassing the client helper.
    for (peer_id, remark, status) in [
        (target, "🌊".repeat(33), Status::Invalid),
        (target, String::from("abc\ndef"), Status::Invalid),
        (1, String::from("Bot"), Status::PermissionDenied),
    ] {
        assert_eq!(
            phone.call(Input::SetContactRemark(rl::SetContactRemarkRequest {
                peer_id,
                remark
            })),
            Err(status)
        );
    }
    for device in [phone, pc, other] {
        device
            .call(Input::ListContacts(rl::ListContactsRequest::default()))
            .unwrap();
        device.take_inbox_change();
    }
}
