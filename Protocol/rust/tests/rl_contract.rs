use ripple_wire::{
    codec,
    rl::{self, Rpc},
};
use rl_runtime::Wire;

#[test]
fn activity_rpc_and_push_require_the_negotiated_layer() {
    use rl::frame::Packet;
    let input = rl::SetChatActionRequest {
        peer_id: 22,
        action: rl::ChatAction::Typing as i32,
    };
    let event = rl::RlEventChatAction {
        peer_id: 22,
        action: input.action,
        ttl_ms: 6000,
    };
    for (request_id, packet) in [
        (1, Packet::Request(rl::rpc::SetChatAction::request(input))),
        (
            1,
            Packet::Response(rl::Response::SetChatAction(rl::SetChatActionResponse {})),
        ),
        (0, Packet::Event(rl::Event::ChatAction(event))),
    ] {
        let frame = rl::Frame { request_id, packet };
        assert!(codec::encode_at(&frame, 1).is_err());
        let bytes = codec::encode_at(&frame, 2).unwrap();
        assert!(codec::decode_body_at(&bytes[4..], 1).is_err());
        assert_eq!(codec::decode_body_at(&bytes[4..], 2).unwrap(), frame);
    }
}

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
fn public_profile_and_hints_match_the_layer_one_contract() {
    assert_eq!(rl::LAYER, 2);
    let user = rl::User {
        user_id: 56,
        nickname: "Kai".into(),
        revision: 1,
        bio: "Hi".into(),
        gender: "女".into(),
        ..Default::default()
    };
    let mut data = user.encode_to_vec().unwrap();
    assert_eq!(
        data,
        [
            0x53, 0x1b, 0x53, 0xfd, 0, 0, 0, 0, 56, 0, 0, 0, 3, 75, 97, 105, 0, 0, 0, 0, 1, 0, 0,
            0, 0, 0, 0, 0, 2, 72, 105, 0, 3, 0xe5, 0xa5, 0xb3,
        ]
    );
    assert_eq!(rl::User::decode(&data).unwrap(), user);
    data[4] = 2;
    assert!(rl::User::decode(&data).is_err());
    for (hint, branch, payload, size) in [
        (
            rl::Event::ProfileChanged(rl::ProfileChanged {
                user_id: 56,
                revision: 1,
            }),
            0xb8a68086u32,
            0x44975563u32,
            20,
        ),
        (
            rl::Event::ProfileAccessChanged(rl::ProfileAccessChanged {}),
            0x48d1a7b2,
            0xee9cd383,
            8,
        ),
    ] {
        let bytes = hint.encode_to_vec().unwrap();
        assert_eq!(bytes.len(), size);
        assert_eq!(bytes[..4], branch.to_le_bytes());
        assert_eq!(bytes[4..8], payload.to_le_bytes());
        assert_eq!(rl::Event::decode(&bytes).unwrap(), hint);
    }
}

#[test]
fn every_profile_edit_mask_round_trips_through_method_dispatch() {
    for mask in 0..16u32 {
        let request = rl::Request::UpdateProfile(rl::UpdateProfileRequest {
            operation_id: vec![0, 1, 2, 3, 4, 5, 0x46, 7, 0x88, 9, 10, 11, 12, 13, 14, 15],
            nickname: (mask & 1 != 0).then(|| "Kai".into()),
            avatar_file_id: (mask & 2 != 0).then(Vec::new),
            bio: (mask & 4 != 0).then(String::new),
            gender: (mask & 8 != 0).then(|| "女".into()),
        });
        let mut bytes = request.encode_to_vec().unwrap();
        assert_eq!(bytes[..4], 0x2130ed9eu32.to_le_bytes());
        assert_eq!(bytes[4..8], mask.to_le_bytes());
        assert_eq!(bytes.len(), 28 + mask.count_ones() as usize * 4);
        assert_eq!(rl::Request::decode_layer(&bytes, 1).unwrap(), request);
        assert_eq!(rl::request_method(&request), rl::rpc::UpdateProfile::METHOD);
        bytes[4] |= 16;
        assert!(rl::Request::decode(&bytes).is_err());
    }
}
