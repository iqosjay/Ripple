use super::*;

fn rename(input: &str) -> Request {
    Request::UpdateProfile(pb::UpdateProfileRequest {
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        nickname: Some(input.to_owned()),
        avatar_file_id: None,
    })
}

#[test]
fn profile_is_public_but_email_and_updates_are_private() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server.clone(), 1);
    let lookup = Request::FindUser(pb::FindUserRequest {
        user_id: USERS[0].id,
    });
    assert_eq!(
        guest(server.clone()).request(lookup.clone()),
        Err(ErrorCode::Unauthenticated)
    );
    for name in [" ", "a\tb", "x\u{202e}", &"猫".repeat(33)] {
        assert_eq!(alice.request(rename(name)), Err(ErrorCode::InvalidArgument));
    }
    let mut request = rename("  远山 🌙  ");
    let Response::UpdateProfile(reply) = alice.request(request.clone()).unwrap() else {
        panic!()
    };
    let profile = reply.profile.unwrap();
    assert_eq!(profile.revision, 2);
    assert_eq!(profile.nickname, "远山 🌙");
    assert_eq!(
        bob.request(lookup.clone()).unwrap(),
        Response::FindUser(pb::FindUserResponse {
            user: Some(profile.clone())
        })
    );
    alice.request(rename("Updated")).unwrap();
    let before = bob.request(lookup.clone()).unwrap();
    alice.request(request.clone()).unwrap();
    assert_eq!(bob.request(lookup.clone()).unwrap(), before);
    let Request::UpdateProfile(update) = &mut request else {
        panic!()
    };
    update.nickname = Some("Changed payload".into());
    assert_eq!(alice.request(request), Err(ErrorCode::IdempotencyMismatch));
    let mut returning = logged_in(server, 0);
    let Response::GetProfile(result) = returning
        .request(Request::GetProfile(pb::GetProfileRequest {}))
        .unwrap()
    else {
        panic!()
    };
    let account = result.account.unwrap();
    assert_eq!(account.email, USERS[0].email);
    assert_eq!(account.profile.unwrap().nickname, "Updated");
    assert_eq!(
        bob.request(Request::FindUser(pb::FindUserRequest { user_id: 999 })),
        Err(ErrorCode::NotFound)
    );
}
