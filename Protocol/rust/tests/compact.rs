use ripple_wire::{codec, rl, rl::frame::Packet};
use rl_runtime::Wire;

#[test]
fn receipt_summary_round_trips_across_negotiated_layers() {
    let summary = rl::ReceiptSummary {
        recipients: 56,
        delivered: 20,
        read: 20,
    };
    let fixed = [
        0xb5, 0xc8, 0x92, 0x19, 56, 0, 0, 0, 20, 0, 0, 0, 20, 0, 0, 0,
    ];
    let compact = [0x4e, 0x96, 0xad, 0x87, 56, 20, 20];
    for layer in [1, 2] {
        assert_eq!(summary.encode_layer(16, &[], layer).unwrap(), fixed);
        assert!(rl::ReceiptSummary::decode_layer(&compact, layer).is_err());
    }
    assert_eq!(summary.encode_layer(7, &[], 3).unwrap(), compact);
    assert_eq!(rl::ReceiptSummary::decode(&fixed).unwrap(), summary);
    assert_eq!(rl::ReceiptSummary::decode(&compact).unwrap(), summary);
    assert!(summary.encode_bounded(6).is_err());
    for cut in 0..compact.len() {
        assert!(rl::ReceiptSummary::decode(&compact[..cut]).is_err());
    }
    for bad in [
        &[0x80, 0][..],
        &[0x81, 0],
        &[255, 255, 255, 255, 16],
        &[1, 0],
    ] {
        let mut data = compact[..6].to_vec();
        data.extend_from_slice(bad);
        assert!(rl::ReceiptSummary::decode(&data).is_err());
    }
}

#[test]
fn dialog_bits_are_not_patch_presence_flags() {
    for bits in 0..8u8 {
        let state = rl::DialogState {
            pinned: bits & 1 != 0,
            muted: bits & 2 != 0,
            archived: bits & 4 != 0,
            draft: "涟音🌊".into(),
            hidden_through: -1,
            ..Default::default()
        };
        let old = state.encode_layer(512, &[], 2).unwrap();
        let mut data = state.encode_layer(512, &[], 3).unwrap();
        assert_eq!(&data[..8], &[0xff, 0x68, 0xff, 0x57, bits, 0, 0, 0]);
        assert_eq!(old.len() - data.len(), 8);
        assert_eq!(rl::DialogState::decode(&old).unwrap(), state);
        assert_eq!(rl::DialogState::decode(&data).unwrap(), state);
        data[4] |= 8;
        assert!(rl::DialogState::decode(&data).is_err());
    }
    for muted in [None, Some(false), Some(true)] {
        let patch = rl::DialogPatch {
            muted,
            ..Default::default()
        };
        let data = patch.encode_to_vec().unwrap();
        assert_eq!(data, patch.encode_layer(128, &[], 2).unwrap());
        assert_eq!(rl::DialogPatch::decode(&data).unwrap(), patch);
    }
}

#[test]
fn conversation_combines_presence_state_and_an_unaligned_counter() {
    for unread_count in [0, 127, 128, 1 << 35, 1 << 63, u64::MAX] {
        let dialog = rl::Conversation {
            peer: Some(rl::conversation::Peer::UserId(8)),
            muted: true,
            unread_count,
            last_visible_message_id: i64::MAX,
            ..Default::default()
        };
        let data = dialog.encode_to_vec().unwrap();
        assert_eq!(&data[4..8], &[5, 0, 0, 0]);
        assert_eq!(rl::Conversation::decode(&data).unwrap(), dialog);
        let base = dialog.encode_layer(256, &[], 2).unwrap();
        assert_eq!(rl::Conversation::decode_layer(&base, 2).unwrap(), dialog);
        if unread_count < 128 {
            assert_eq!(base.len() - data.len(), 11);
        }
    }
}

#[test]
fn a_recoded_request_keeps_its_method_and_dispatch_semantics() {
    let request = rl::Request::GetUpdates(rl::GetUpdatesRequest {
        after_seq: 0,
        limit: 64,
    });
    let frame = rl::Frame {
        request_id: 1,
        packet: Packet::Request(request),
    };
    let fixed = codec::encode_at(&frame, 2).unwrap();
    let compact = codec::encode_at(&frame, 3).unwrap();
    assert_eq!(fixed.len(), 36);
    assert_eq!(compact.len(), 33);
    assert_eq!(&compact[..4], &[0, 0, 0, 29]);
    assert_eq!(&fixed[20..24], &0xc08956bau32.to_le_bytes());
    assert_eq!(&compact[20..24], &0xe33ce453u32.to_le_bytes());
    assert_eq!(codec::decode_body_at(&fixed[4..], 2).unwrap(), frame);
    assert_eq!(codec::decode_body_at(&compact[4..], 3).unwrap(), frame);
    assert!(codec::decode_body_at(&compact[4..], 2).is_err());
}
