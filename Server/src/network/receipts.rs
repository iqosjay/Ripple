//! Project owned replies and pushes once, after persistence and before serialization.
use ripple_wire::rl::{self, frame::Packet, sync_event::Update, Event, Response};
use std::io;

fn message(item: &mut rl::ChatMessage) -> io::Result<()> {
    if let Some(receipt) = &mut item.my_receipt {
        // Never hide an inconsistent association by discarding its key.
        if item.key.is_none() || receipt.key != item.key {
            return Err(rl_runtime::invalid("inconsistent embedded receipt"));
        }
        receipt.key = None;
    }
    Ok(())
}

fn conversation(dialog: &mut rl::Conversation) -> io::Result<()> {
    dialog.last_message.iter_mut().try_for_each(message)
}

fn update(event: &mut rl::SyncEvent) -> io::Result<()> {
    match event.update.as_mut() {
        Some(Update::Message(item)) => message(item),
        Some(Update::Conversation(change)) => {
            change.conversation.iter_mut().try_for_each(conversation)
        }
        _ => Ok(()),
    }
}

pub(super) fn project(frame: &mut rl::Frame, layer: u32) -> io::Result<()> {
    if !(1..=ripple_wire::LAYER).contains(&layer) {
        return Err(rl_runtime::invalid("unsupported receipt layer"));
    }
    match &mut frame.packet {
        Packet::Response(Response::GetHistory(page)) => {
            page.messages.iter_mut().try_for_each(message)
        }
        Packet::Response(Response::ListConversations(page)) => {
            page.conversations.iter_mut().try_for_each(conversation)
        }
        Packet::Response(Response::SetMute(change)) => {
            change.conversation.iter_mut().try_for_each(conversation)
        }
        Packet::Response(Response::GetUpdates(page)) => page.events.iter_mut().try_for_each(update),
        Packet::Event(Event::Sync(event)) => update(event),
        // ReportRead, ReportDelivered and standalone receipt updates retain their keys.
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ripple_wire::codec;

    fn incoming() -> rl::ChatMessage {
        let key = Some(rl::MessageKey {
            conversation_id: 42,
            message_id: 9,
        });
        rl::ChatMessage {
            key,
            my_receipt: Some(rl::Receipt {
                key,
                user_id: 7,
                delivered_at: Some(10),
                read_at: Some(11),
            }),
            ..Default::default()
        }
    }

    fn reply(payload: Response) -> rl::Frame {
        rl::Frame {
            request_id: 1,
            packet: Packet::Response(payload),
        }
    }

    #[test]
    fn mixed_private_page_matches_the_independent_frame_sizes() {
        let mut messages = Vec::new();
        for i in 0..64u8 {
            let mut m = incoming();
            m.key = Some(rl::MessageKey {
                conversation_id: (42_i64 << 32) | 7,
                message_id: i64::from(i) + 1,
            });
            m.sender_id = if i < 32 { 7 } else { 42 };
            m.created_at = 100 + i64::from(i);
            m.client_message_id = vec![0; 16];
            m.client_message_id[6] = 0x40;
            m.client_message_id[8] = 0x80;
            m.client_message_id[15] = i;
            m.body = Some(rl::MessageBody {
                content: Some(rl::message_body::Content::Text(rl::TextContent {
                    text: "涟音测试".into(),
                    mentions: vec![],
                })),
            });
            if i < 32 {
                m.my_receipt = None;
                m.author_summary = Some(rl::ReceiptSummary {
                    recipients: 1,
                    delivered: 1,
                    read: 1,
                });
            } else {
                let r = m.my_receipt.as_mut().unwrap();
                r.key = m.key;
                r.delivered_at = Some(m.created_at + 1);
                r.read_at = Some(m.created_at + 2);
            }
            messages.push(m);
        }
        let mut frame = reply(Response::GetHistory(rl::GetHistoryResponse {
            messages,
            page: Some(rl::PageInfo::default()),
            has_newer: false,
        }));
        project(&mut frame, 1).unwrap();
        let bytes = codec::encode_at(&frame, 1).unwrap();
        assert_eq!(bytes.len(), 7572);
        assert_eq!(codec::decode_body_at(&bytes[4..], 1).unwrap(), frame);
    }

    #[test]
    fn sync_pushes_use_the_same_parent_key_as_history() {
        let mut frame = rl::Frame {
            request_id: 0,
            packet: Packet::Event(Event::Sync(rl::SyncEvent {
                sync_seq: 1,
                update: Some(Update::Message(Box::new(incoming()))),
            })),
        };
        let before = codec::encode_at(&frame, 1).unwrap();
        project(&mut frame, 1).unwrap();
        let after = codec::encode_at(&frame, 1).unwrap();
        assert_eq!(before.len() - after.len(), 20);
        assert_eq!(codec::decode_body_at(&after[4..], 1).unwrap(), frame);
    }

    #[test]
    fn history_and_previews_drop_exactly_one_key_per_incoming_message() {
        let conversation = rl::Conversation {
            last_message: Some(incoming()),
            ..Default::default()
        };
        let history = rl::GetHistoryResponse {
            messages: vec![incoming()],
            ..Default::default()
        };
        let inbox = rl::ListConversationsResponse {
            conversations: vec![conversation],
            ..Default::default()
        };
        for frame in [
            reply(Response::GetHistory(history)),
            reply(Response::ListConversations(inbox)),
        ] {
            for layer in [0, ripple_wire::LAYER + 1] {
                assert!(project(&mut frame.clone(), layer).is_err());
            }
            for layer in 1..=ripple_wire::LAYER {
                let mut projected = frame.clone();
                let before = codec::encode_at(&frame, layer).unwrap();
                project(&mut projected, layer).unwrap();
                let after = codec::encode_at(&projected, layer).unwrap();
                assert_eq!(before.len() - after.len(), 20);
                assert_eq!(
                    codec::decode_body_at(&after[4..], layer).unwrap(),
                    projected
                );
            }
        }
    }

    #[test]
    fn malformed_associations_fail_and_standalone_receipts_keep_the_key() {
        let mut bad = incoming();
        bad.key.as_mut().unwrap().message_id += 1;
        assert!(message(&mut bad).is_err());
        bad.key = None;
        assert!(message(&mut bad).is_err());
        let receipts = vec![incoming().my_receipt.unwrap()];
        let mut frame = reply(Response::ReportRead(rl::ReportReadResponse { receipts }));
        let expected = frame.clone();
        project(&mut frame, 1).unwrap();
        assert_eq!(frame, expected);
    }
}
