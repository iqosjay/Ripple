use ripple_wire::rl as production;
use rl_layer_fixture::{self as rl, Rpc};
use rl_runtime::Wire;

fn write(value: &impl Wire, layer: u32) -> Vec<u8> {
    value.encode_layer(1024, &[], layer).unwrap()
}

fn profile() -> rl::User {
    rl::User {
        user_id: 56,
        nickname: "Kai".into(),
        revision: 1,
        bio: "Hi".into(),
        gender: "女".into(),
        badge: Some("A".into()),
        ..Default::default()
    }
}

#[test]
fn a_read_only_badge_is_projected_per_connection() {
    let user = profile();
    let mut old = write(&user, 1);
    let mut new = write(&user, 2);
    assert_eq!(
        old,
        b"\x53\x1b\x53\xfd\0\0\0\0\x38\0\0\0\x03Kai\0\0\0\0\
        \x01\0\0\0\0\0\0\0\x02Hi\0\x03\xe5\xa5\xb3"
    );
    assert_eq!(
        new,
        b"\x2e\x5b\x96\xdd\x02\0\0\0\x38\0\0\0\x03Kai\0\0\0\0\
        \x01\0\0\0\0\0\0\0\x02Hi\0\x03\xe5\xa5\xb3\x01A\0\0"
    );
    assert_eq!(write(&user, 1), old);
    assert_eq!(rl::User::decode_layer(&new, 2).unwrap(), user);
    assert_eq!(production::User::decode(&old).unwrap().gender, "女");
    assert!(production::User::decode(&new).is_err());
    assert!(rl::User::decode_layer(&new, 1).is_err());
    let without = rl::User {
        badge: None,
        ..user
    };
    assert_eq!(rl::User::decode_layer(&old, 2).unwrap(), without);
    new.truncate(old.len());
    new[4] = 0;
    assert_eq!(write(&without, 2), new);
    old[4] = 2;
    assert!(rl::User::decode_layer(&old, 2).is_err());
}

#[test]
fn nested_values_use_the_connection_layer_even_inside_a_base_constructor() {
    let user = rl::User {
        avatar: Some(rl::FileInfo {
            size: 77,
            label: "a".into(),
        }),
        ..profile()
    };
    let result = rl::Response::UpdateProfile(rl::UpdateProfileResponse {
        profile: Some(user),
    });
    let old = write(&result, 1);
    let new = write(&result, 2);
    assert_eq!(&new[..8], &old[..8]);
    assert_eq!(old[12], 1);
    assert_eq!(new[12], 3);
    assert_eq!(rl::Response::decode_layer(&new, 2).unwrap(), result);
    let rl::Response::UpdateProfile(old) = rl::Response::decode_layer(&old, 2).unwrap() else {
        panic!("unexpected response");
    };
    let old = old.profile.unwrap();
    assert_eq!(old.badge, None);
    assert_eq!(old.avatar.unwrap().label, "");
    // A reader can also receive a historical parent ID containing a current child.
    let mut mixed = new;
    mixed[8..12].copy_from_slice(&production::User::ID.to_le_bytes());
    mixed[12] = 1;
    mixed.truncate(mixed.len() - 4);
    let rl::Response::UpdateProfile(mixed_user) = rl::Response::decode_layer(&mixed, 2).unwrap()
    else {
        panic!("unexpected response");
    };
    assert_eq!(mixed_user.profile.unwrap().avatar.unwrap().label, "a");
    assert!(rl::Response::decode_layer(&mixed, 1).is_err());
}

#[test]
fn the_same_profile_patch_survives_a_layer_change() {
    for (flags, gender, payload) in [
        (1u32, None, &b"\x03Kai"[..]),
        (8, Some(""), &b"\0\0\0\0"[..]),
        (8, Some("女"), &b"\x03\xe5\xa5\xb3"[..]),
        (12, Some("女"), &b"\0\0\0\0\x03\xe5\xa5\xb3"[..]),
    ] {
        let request = rl::rpc::UpdateProfile::request(rl::UpdateProfileRequest {
            operation_id: vec![0, 1, 2, 3, 4, 5, 0x46, 7, 0x88, 9, 10, 11, 12, 13, 14, 15],
            nickname: (flags & 1 != 0).then(|| "Kai".into()),
            bio: (flags & 4 != 0).then(String::new),
            gender: gender.map(str::to_owned),
            ..Default::default()
        });
        let old = write(&request, 1);
        assert_eq!(write(&request, 2), old);
        assert_eq!(&old[..4], b"\x9e\xed\x30\x21");
        assert_eq!(&old[4..8], &flags.to_le_bytes());
        assert_eq!(
            &old[8..28],
            b"\x10\0\x01\x02\x03\x04\x05\x46\x07\x88\x09\x0a\x0b\x0c\x0d\x0e\x0f\0\0\0"
        );
        assert_eq!(&old[28..], payload);
        assert_eq!(rl::Request::decode_layer(&old, 2).unwrap(), request);
        let production::Request::UpdateProfile(patch) = production::Request::decode(&old).unwrap()
        else {
            panic!("unexpected request");
        };
        assert_eq!(patch.gender.as_deref(), gender);
    }
}

#[test]
fn an_append_followed_by_recode_keeps_each_historical_decoder() {
    let count = rl::Counted {
        count: 56,
        note: None,
    };
    let expected: [&[u8]; 3] = [
        b"\xee\x09\xf9\x1d\x38\0\0\0",
        b"\x94\x68\xe9\x2d\0\0\0\0\x38\0\0\0",
        b"\x38\x44\x8f\xf3\0\0\0\0\x38",
    ];
    for (layer, bytes) in (1..=3).zip(expected) {
        assert_eq!(write(&count, layer), bytes);
        assert_eq!(rl::Counted::decode_layer(bytes, 3).unwrap(), count);
        if layer > 1 {
            assert!(rl::Counted::decode_layer(bytes, layer - 1).is_err());
        }
    }
    let with_note = rl::Counted {
        note: Some("A".into()),
        ..count
    };
    let bytes = write(&with_note, 3);
    assert_eq!(&bytes[8..], b"\x38\x01A\0\0");
    assert_eq!(rl::Counted::decode_layer(&bytes, 3).unwrap(), with_note);
}

#[test]
fn a_zero_field_base_and_bit_31_keep_boolean_presence_distinct() {
    let marker = rl::Marker {
        enabled: true,
        checked: Some(false),
        icon: Some("X".into()),
    };
    let base = write(&marker, 1);
    assert_eq!(base.len(), 4);
    assert_eq!(rl::Marker::decode(&base).unwrap(), rl::Marker::default());
    let mut middle = write(&marker, 5);
    assert_eq!(middle, write(&marker, 2));
    assert_eq!(&middle[4..], b"\x01\0\0\x80\x37\x97\x79\xbc");
    assert_eq!(rl::Marker::decode(&middle).unwrap().icon, None);
    middle[4] |= 2;
    assert!(rl::Marker::decode(&middle).is_err());
    let last = write(&marker, 6);
    assert_eq!(&last[4..8], b"\x03\0\0\x80");
    assert_eq!(rl::Marker::decode(&last).unwrap(), marker);
    assert!(rl::Marker::decode_layer(&last, 5).is_err());
}

#[test]
fn historical_inputs_dispatch_to_one_method_and_layer_checked_results() {
    let input = rl::rpc::Fetch::request(rl::FetchRequest {
        id: 56,
        include: false,
    });
    let old = write(&input, 1);
    let new = write(&input, 2);
    assert_eq!(old, b"\xea\xf9\xc4\xb9\x38\0\0\0");
    assert_eq!(new, b"\xb2\x36\x50\xf9\0\0\0\0\x38\0\0\0");
    assert!(rl::Method::try_from(0xb9c4f9eau32 as i32).is_err());
    assert!(rl::Request::decode_layer(&new, 1).is_err());
    for bytes in [old, new] {
        let decoded = rl::Request::decode_layer(&bytes, 2).unwrap();
        assert_eq!(rl::request_method(&decoded), rl::rpc::Fetch::METHOD);
        assert_eq!(decoded, input);
    }
    let response = rl::Response::Item(rl::Item::User(rl::RlItemUser {
        user: profile(),
        title: "sample".into(),
    }));
    assert!(rl::Method::Fetch.accepts(&response));
    assert!(!rl::Method::UpdateProfile.accepts(&response));
    assert!(rl::Method::Fetch.accepts(&rl::Response::Error(rl::Failure { code: 1 })));
    assert_eq!(
        rl::Response::decode_layer(&write(&response, 2), 2).unwrap(),
        response
    );
    let rl::Response::Item(rl::Item::User(base)) =
        rl::Response::decode(&write(&response, 1)).unwrap()
    else {
        panic!("unexpected response");
    };
    assert_eq!(base.title, "");
    assert_eq!(base.user.badge, None);
    let extra = rl::Response::Item(rl::Item::Extra(rl::RlItemExtra { value: 5 }));
    assert!(extra.encode_layer(1024, &[], 2).is_err());
    assert!(rl::Response::decode_layer(&write(&extra, 3), 2).is_err());
    let inspect = rl::rpc::Inspect::request(rl::InspectRequest {});
    assert!(inspect.encode_layer(1024, &[], 2).is_err());
    assert!(rl::Request::decode_layer(&write(&inspect, 3), 2).is_err());
}
