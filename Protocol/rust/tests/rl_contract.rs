use ripple_wire::{
    codec,
    rl::{self, Rpc},
};
use rl_runtime::Wire;

#[test]
fn typed_rpcs_share_method_ids_and_reject_unrelated_responses() {
    type Profile = rl::rpc::GetProfile;
    let input = Profile::request(rl::GetProfileRequest {});
    assert_eq!(Profile::METHOD as u32, rl::GetProfileRequest::ID);
    assert_eq!(
        input.encode_to_vec().unwrap(),
        rl::GetProfileRequest::ID.to_le_bytes()
    );
    assert_eq!(rl::request_method(&input), Profile::METHOD);
    let wrong = rl::Response::Logout(rl::LogoutResponse {});
    assert_eq!(Profile::response(wrong), None);
    let success = rl::Response::GetProfile(rl::GetProfileResponse { account: None });
    assert!(Profile::METHOD.accepts(&success));
    assert!(Profile::response(success).is_some());
}

#[test]
fn profile_edits_keep_omission_distinct_in_storage_and_on_the_wire() {
    let omitted = rl::UpdateProfileRequest::default();
    let clear = rl::UpdateProfileRequest {
        bio: Some(String::new()),
        avatar_file_id: Some(vec![]),
        ..Default::default()
    };
    let data = clear.encode_to_vec().unwrap();
    assert_ne!(data, omitted.encode_to_vec().unwrap());
    assert_eq!(rl::UpdateProfileRequest::decode(&data).unwrap(), clear);
}

#[test]
fn malformed_frames_are_rejected_or_canonical() {
    let sample = rl::Frame {
        request_id: 1,
        packet: rl::frame::Packet::Request(rl::rpc::SendMessage::request(rl::SendMessageRequest {
            conversation_id: 2,
            client_message_id: vec![3; 16],
            body: Some(rl::MessageBody {
                content: Some(rl::message_body::Content::Text(rl::TextContent {
                    text: "Hello 🌊".into(),
                    mentions: vec![],
                })),
            }),
        })),
    };
    let bytes = sample.encode_to_vec().unwrap();
    for index in 0..bytes.len() {
        let mut candidate = bytes.clone();
        assert!(codec::decode_body(&bytes[..index]).is_err());
        for byte in 0..=255 {
            candidate[index] = byte;
            if let Ok(frame) = codec::decode_body(&candidate) {
                assert_eq!(frame.encode_to_vec().unwrap(), candidate);
            }
        }
    }
    assert!(rl::MessageBody::decode(b"RL01\x01\xff\xff\xff\xff").is_err());
    assert!(codec::decode_body(&[8, 1, 16, 1, 24, 4, 106, 0]).is_err());
}

#[test]
fn old_and_new_profile_constructors_are_dispatched_by_id() {
    let current = rl::User {
        user_id: 7,
        nickname: "sample".into(),
        bio: "public".into(),
        ..Default::default()
    };
    let base = current.encode_layer(512, &[], 1).unwrap();
    let latest = current.encode_to_vec().unwrap();
    assert_eq!(&base[..4], &0x691d074du32.to_le_bytes());
    assert_eq!(&latest[..4], &0xb9ea4cbeu32.to_le_bytes());
    assert_eq!(rl::User::decode(&latest).unwrap(), current);
    assert_eq!(
        rl::User::decode(&base).unwrap(),
        rl::User {
            bio: String::new(),
            ..current
        }
    );
    assert!(rl::User::decode_layer(&latest, 1).is_err());
    let mut invalid = latest;
    invalid[7] = 0x80;
    assert!(rl::User::decode(&invalid).is_err());
    assert!(rl::Account::decode(&base).is_err());
}

#[test]
fn changing_a_function_signature_keeps_its_previous_decoder() {
    let update = rl::Request::UpdateProfile(rl::UpdateProfileRequest {
        nickname: Some("updated".into()),
        ..Default::default()
    });
    let old = update.encode_layer(512, &[], 1).unwrap();
    let latest = update.encode_layer(512, &[], 2).unwrap();
    assert_eq!(&old[..4], &0xcf20f0f2u32.to_le_bytes());
    assert_eq!(&latest[..4], &0xe26bb486u32.to_le_bytes());
    assert_eq!(rl::Request::decode_layer(&old, 1).unwrap(), update);
    assert_eq!(rl::Request::decode_layer(&old, 2).unwrap(), update);
    assert!(rl::Request::decode_layer(&latest, 1).is_err());
}
