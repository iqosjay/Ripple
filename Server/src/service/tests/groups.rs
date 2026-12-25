use super::*;

fn key() -> Vec<u8> {
    Uuid::new_v4().as_bytes().to_vec()
}

fn create() -> Request {
    Request::CreateGroup(pb::CreateGroupRequest {
        operation_id: key(),
        name: " Test group 🌊 ".into(),
        join_policy: pb::JoinPolicy::Open as i32,
        ..Default::default()
    })
}

fn join(group_id: i32) -> Request {
    Request::JoinGroup(pb::JoinGroupRequest {
        group_id,
        operation_id: key(),
    })
}

fn send(id: i32, text: &str) -> Request {
    let Request::SendMessage(mut message) = text_message(text) else {
        unreachable!()
    };
    message.conversation_id = id.into();
    Request::SendMessage(message)
}

fn history(id: i32, cursor: Vec<u8>) -> Request {
    Request::GetHistory(pb::GetHistoryRequest {
        include_media: false,
        conversation_id: id.into(),
        pagination: Some(pb::SnapshotPage {
            page: Some(pb::PageRequest { limit: 2, cursor }),
            ..Default::default()
        }),
    })
}

fn start(a: &mut Client) -> i32 {
    let request = create();
    let result = a.request(request.clone()).unwrap();
    assert_eq!(Ok(result.clone()), a.request(request));
    let Response::CreateGroup(created) = result else {
        panic!()
    };
    let group = created.group.unwrap();
    assert_eq!("Test group 🌊", group.name);
    assert_eq!(USERS[0].id, group.owner_id);
    group.group_id
}

fn ids(client: &mut Client, id: i32, cursor: Vec<u8>) -> (Vec<i64>, Vec<u8>) {
    let Response::GetHistory(page) = client.request(history(id, cursor)).unwrap() else {
        panic!()
    };
    let info = page.page.unwrap();
    assert_eq!(info.has_more, !info.next_cursor.is_empty());
    (
        page.messages
            .iter()
            .map(|m| m.key.unwrap().message_id)
            .collect(),
        info.next_cursor,
    )
}

fn profile(group_id: i32, include_avatar: bool) -> Request {
    Request::GetGroup(pb::GetGroupRequest {
        group_id,
        include_avatar,
    })
}

#[test]
fn group_profiles_are_bounded_and_only_current_members_can_read_images() {
    let server = crate::demo::server();
    let mut a = logged_in(server.clone(), 0);
    let mut b = logged_in(server, 1);
    let Request::CreateGroup(mut input) = create() else {
        unreachable!()
    };
    for text in ["a\u{202e}b", "a\u{0}b", &"🌊".repeat(257)] {
        input.description = text.into();
        assert_eq!(
            Err(ErrorCode::InvalidArgument),
            a.request(Request::CreateGroup(input.clone()))
        );
    }
    input.description = "  Hello 🌊\nNext  ".into();
    input.avatar_jpeg = vec![0; 256 * 1024 + 1];
    assert_eq!(
        Err(ErrorCode::FileTooLarge),
        a.request(Request::CreateGroup(input.clone()))
    );
    input.avatar_jpeg = vec![1, 2, 3];
    assert_eq!(
        Err(ErrorCode::InvalidArgument),
        a.request(Request::CreateGroup(input.clone()))
    );
    let jpeg = super::transfer::single_pixel_jpeg();
    input.avatar_jpeg = jpeg.clone();
    let reply = a.request(Request::CreateGroup(input.clone())).unwrap();
    assert_eq!(
        Ok(reply.clone()),
        a.request(Request::CreateGroup(input.clone()))
    );
    input.description.clear();
    assert_eq!(
        Err(ErrorCode::IdempotencyMismatch),
        a.request(Request::CreateGroup(input))
    );
    let Response::CreateGroup(created) = reply else {
        unreachable!()
    };
    let meta = created.group.unwrap();
    assert_eq!("Hello 🌊\nNext", meta.description);
    assert_eq!(16, meta.avatar_file_id.len());
    let id = meta.group_id;
    assert_eq!(Err(ErrorCode::NotMember), b.request(profile(id, true)));
    b.request(join(id)).unwrap();
    let Response::GetGroup(summary) = b.request(profile(id, false)).unwrap() else {
        unreachable!()
    };
    assert!(summary.avatar_jpeg.is_empty());
    let Response::GetGroup(details) = b.request(profile(id, true)).unwrap() else {
        unreachable!()
    };
    assert_eq!(jpeg, details.avatar_jpeg);
    assert_eq!(meta.avatar_file_id, details.group.unwrap().avatar_file_id);
    b.request(Request::LeaveGroup(pb::LeaveGroupRequest {
        group_id: id,
        operation_id: key(),
    }))
    .unwrap();
    assert_eq!(Err(ErrorCode::NotMember), b.request(profile(id, true)));
}

fn membership_scenario(mut a: Client, mut b: Client) -> i32 {
    let id = start(&mut a);
    a.request(send(id, "before")).unwrap();
    assert_eq!(Err(ErrorCode::NotMember), b.request(history(id, vec![])));
    assert_eq!(Err(ErrorCode::NotMember), b.request(send(id, "outside")));
    let enter = join(id);
    let first = b.request(enter.clone()).unwrap();
    assert_eq!(Ok(first), b.request(enter));
    assert_eq!(Err(ErrorCode::Conflict), b.request(join(id)));
    assert!(ids(&mut b, id, vec![]).0.is_empty());
    let Response::ListGroups(list) = b.request(Request::ListGroups(Default::default())).unwrap()
    else {
        panic!()
    };
    assert!(list.groups.iter().any(|g| g.group_id == id));
    let members = Request::ListMembers(pb::ListMembersRequest {
        group_id: id,
        page: None,
    });
    let Response::ListMembers(roster) = b.request(members.clone()).unwrap() else {
        panic!()
    };
    assert_eq!(2, roster.members.len());
    assert_eq!(pb::GroupRole::Owner as i32, roster.members[0].role);
    let request = send(id, "multi\nline 🌊");
    let sent = b.request(request.clone()).unwrap();
    assert_eq!(Ok(sent), b.request(request.clone()));
    let Request::SendMessage(mut changed) = request else {
        panic!()
    };
    changed.body = None;
    assert_eq!(
        Err(ErrorCode::IdempotencyMismatch),
        b.request(Request::SendMessage(changed))
    );
    let disband = Request::DissolveGroup(pb::DissolveGroupRequest {
        group_id: id,
        operation_id: key(),
    });
    assert_eq!(Err(ErrorCode::PermissionDenied), b.request(disband));
    b.request(Request::LeaveGroup(pb::LeaveGroupRequest {
        group_id: id,
        operation_id: key(),
    }))
    .unwrap();
    assert_eq!(Err(ErrorCode::NotMember), b.request(members));
    a.request(send(id, "absent")).unwrap();
    b.request(join(id)).unwrap();
    a.request(send(id, "after")).unwrap();
    b.request(send(id, &"x".repeat(4096))).unwrap();
    let (numbers, cursor) = ids(&mut b, id, vec![]);
    assert_eq!(vec![4, 5], numbers);
    assert_eq!(
        Err(ErrorCode::InvalidArgument),
        a.request(history(id, cursor.clone()))
    );
    assert_eq!((vec![2], vec![]), ids(&mut b, id, cursor));
    assert_eq!(vec![4, 5], ids(&mut a, id, vec![]).0);
    id
}

#[test]
fn groups_isolate_membership_periods_and_private_updates() {
    let server = crate::demo::server();
    assert_eq!(
        Err(ErrorCode::Unauthenticated),
        guest(server.clone()).request(create())
    );
    let id = membership_scenario(logged_in(server.clone(), 0), logged_in(server.clone(), 1));
    let mut a = logged_in(server.clone(), 0);
    let mut b = logged_in(server, 1);
    let other = start(&mut a);
    assert_ne!(other, id);
    assert_eq!(Err(ErrorCode::NotMember), b.request(history(other, vec![])));
    let Response::GetUpdates(private) = b.request(Request::GetUpdates(Default::default())).unwrap()
    else {
        panic!()
    };
    assert!(private.events.is_empty());
    b.request(Request::SetMute(pb::SetMuteRequest {
        operation_id: key(),
        conversation_id: id.into(),
        muted: Some(true),
    }))
    .unwrap();
    let Response::ListGroups(settings) =
        b.request(Request::ListGroups(Default::default())).unwrap()
    else {
        panic!()
    };
    assert_eq!(settings.muted_group_ids, vec![id]);
    a.request(Request::DissolveGroup(pb::DissolveGroupRequest {
        group_id: id,
        operation_id: key(),
    }))
    .unwrap();
    assert_eq!(Err(ErrorCode::NotFound), b.request(history(id, vec![])));
    assert_eq!(Err(ErrorCode::NotFound), b.request(join(id)));
}

#[test]
fn invalid_names_and_media_cannot_create_group_messages() {
    let server = crate::demo::server();
    let mut a = logged_in(server, 0);
    for name in ["", "a\u{202e}b", "line\nbreak", &"🌊".repeat(33)] {
        let Request::CreateGroup(mut input) = create() else {
            unreachable!()
        };
        input.name = name.into();
        assert_eq!(
            Err(ErrorCode::InvalidArgument),
            a.request(Request::CreateGroup(input))
        );
    }
    let id = start(&mut a);
    let Request::SendMessage(mut input) = send(id, "unused") else {
        unreachable!()
    };
    input.body = Some(pb::MessageBody {
        content: Some(pb::message_body::Content::Image(Default::default())),
    });
    assert_eq!(
        Err(ErrorCode::InvalidArgument),
        a.request(Request::SendMessage(input))
    );
    assert_eq!(
        Err(ErrorCode::InvalidArgument),
        a.request(send(id, &"x".repeat(4097)))
    );
    assert!(ids(&mut a, id, vec![]).0.is_empty());
}

fn concurrent(server: &Services) {
    let (mut a, _) = android_login(server, Uuid::new_v4());
    let mut desktop = logged_in(server.clone(), 0);
    let id = start(&mut a);
    let request = send(id, "retry");
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let left = s.spawn(|| {
            barrier.wait();
            a.request(request.clone()).unwrap()
        });
        barrier.wait();
        let right = desktop.request(request.clone()).unwrap();
        assert_eq!(left.join().unwrap(), right);
    });
    assert_eq!(vec![1], ids(&mut a, id, vec![]).0);
    let mut b = logged_in(server.clone(), 1);
    b.request(join(id)).unwrap();
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            barrier.wait();
            for _ in 0..12 {
                a.request(send(id, "first")).unwrap();
            }
        });
        barrier.wait();
        for _ in 0..12 {
            b.request(send(id, "second")).unwrap();
        }
        writer.join().unwrap();
    });
    let Response::GetHistory(result) = b
        .request(Request::GetHistory(pb::GetHistoryRequest {
            include_media: false,
            conversation_id: id.into(),
            pagination: None,
        }))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (2..=25).collect::<Vec<_>>(),
        result
            .messages
            .iter()
            .map(|m| m.key.unwrap().message_id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn duplicate_group_send_is_serialized() {
    concurrent(&crate::demo::server());
}

#[test]
#[ignore = "requires an isolated local MySQL database with migrations 0006 and 0009"]
fn mysql_groups_survive_pool_replacement() {
    let url = std::env::var("RIPPLE_MYSQL_URL").unwrap();
    assert!(url.ends_with("/ripple_group_test"));
    let open = || {
        let mut services = crate::demo::server();
        Arc::get_mut(&mut services.0).unwrap().groups =
            Groups::mysql(crate::repository::database::open().unwrap(), false);
        services
    };
    let server = open();
    concurrent(&server);
    let id = membership_scenario(logged_in(server.clone(), 0), logged_in(server.clone(), 1));
    drop(server);
    let mut b = logged_in(open(), 1);
    assert_eq!(vec![4, 5], ids(&mut b, id, vec![]).0);
    let email = Groups::mysql(crate::repository::database::open().unwrap(), true);
    let user = pb::User {
        user_id: USERS[1].id,
        nickname: "Email".into(),
        ..Default::default()
    };
    assert_eq!(
        Err(ErrorCode::NotFound),
        email.request(&user, join(id), &Default::default(), &mut None)
    );
}

#[tokio::test]
async fn group_notices_are_opt_in_coalesced_and_bound_to_membership() {
    let server = crate::demo::server();
    let mut a = logged_in(server.clone(), 0);
    let mut b = logged_in(server, 1);
    let watch = Request::ListGroups(pb::ListGroupsRequest {
        watch_changes: true,
        ..Default::default()
    });
    b.request(watch).unwrap();
    let id = start(&mut a);
    a.request(send(id, "before")).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(20), b.next_payload())
            .await
            .is_err()
    );
    b.request(join(id)).unwrap();
    a.request(send(id, "member")).unwrap();
    let event = tokio::time::timeout(Duration::from_secs(1), b.next_payload())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event, pb::event::Payload::GroupListChanged(_)));
    assert!(
        tokio::time::timeout(Duration::from_millis(20), b.next_payload())
            .await
            .is_err()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(20), a.next_payload())
            .await
            .is_err()
    );
    b.request(Request::LeaveGroup(pb::LeaveGroupRequest {
        group_id: id,
        operation_id: key(),
    }))
    .unwrap();
    tokio::time::timeout(Duration::from_secs(1), b.next_payload())
        .await
        .unwrap()
        .unwrap();
    a.request(send(id, "after")).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(20), b.next_payload())
            .await
            .is_err()
    );
}
