use super::*;
use pb::sync_event::Update;
use std::sync::Barrier;

fn delivered(ids: &[i64]) -> Request {
    Request::ReportDelivered(pb::ReportDeliveredRequest {
        conversation_id: CHAT_ID,
        message_ids: ids.to_vec(),
    })
}

fn read(ids: &[i64]) -> Request {
    Request::ReportRead(pb::ReportReadRequest {
        conversation_id: CHAT_ID,
        message_ids: ids.to_vec(),
    })
}

fn readers(id: i64) -> Request {
    Request::ListReaders(pb::ListReadersRequest {
        key: Some(pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: id,
        }),
        page: None,
    })
}

pub(super) fn delete(ids: &[i64], for_everyone: bool) -> Request {
    Request::DeleteMessages(pb::DeleteMessagesRequest {
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        conversation_id: CHAT_ID,
        message_ids: ids.to_vec(),
        for_everyone,
    })
}

fn updates(client: &mut Client, after_seq: i64, limit: u32) -> pb::GetUpdatesResponse {
    let Response::GetUpdates(page) = client
        .request(Request::GetUpdates(pb::GetUpdatesRequest {
            after_seq,
            limit,
        }))
        .unwrap()
    else {
        panic!("Expected updates")
    };
    assert_eq!(page.through_seq, after_seq + page.events.len() as i64);
    for (index, event) in page.events.iter().enumerate() {
        assert_eq!(event.sync_seq, after_seq + index as i64 + 1);
    }
    page
}

fn message(event: &pb::SyncEvent) -> &pb::ChatMessage {
    let Some(Update::Message(message)) = &event.update else {
        panic!("Expected visible message")
    };
    message
}

fn deleted(event: &pb::SyncEvent, id: i64) {
    assert_eq!(
        event.update,
        Some(Update::Deleted(pb::MessagesDeleted {
            conversation_id: CHAT_ID,
            message_ids: vec![id],
        }))
    );
}

async fn next(client: &mut Client) -> pb::SyncEvent {
    tokio::time::timeout(Duration::from_secs(1), client.next_event())
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn sparse_reads_sync_per_account_without_advancing_over_unseen_messages() {
    let server = crate::demo::server();
    let mut author = push_client(&server, 1);
    let mut reader = push_client(&server, 0);
    let (mut other, _) = android_login(&server, Uuid::new_v4());
    for _ in 0..3 {
        author.request(text_request()).unwrap();
        let incoming = next(&mut reader).await;
        let outgoing = next(&mut author).await;
        let receipt = message(&incoming).my_receipt.unwrap();
        assert_eq!(receipt.user_id, USERS[0].id);
        assert!(receipt.read_at.is_none() && receipt.delivered_at.is_none());
        assert_eq!(message(&outgoing).author_summary.unwrap().recipients, 1);
    }
    let Response::ReportDelivered(initial) = reader.request(delivered(&[1])).unwrap() else {
        panic!("Expected delivery");
    };
    assert!(initial.receipts[0].delivered_at.is_some() && initial.receipts[0].read_at.is_none());
    let Response::ReportRead(result) = other.request(read(&[3, 1])).unwrap() else {
        panic!("Expected read");
    };
    assert_eq!(result.receipts.len(), 2);
    assert_eq!(result.receipts[0].key.unwrap().message_id, 3);
    assert_eq!(result.receipts[0].delivered_at, result.receipts[0].read_at);
    assert_eq!(
        result.receipts[1].delivered_at,
        initial.receipts[0].delivered_at
    );
    assert!(result
        .receipts
        .iter()
        .all(|receipt| receipt.read_at.is_some()));
    let Response::ReportDelivered(late) = reader.request(delivered(&[3, 1])).unwrap() else {
        panic!("Expected delivery");
    };
    assert_eq!(late.receipts, result.receipts);
    assert_eq!(
        reader.request(read(&[3, 1])).unwrap(),
        Response::ReportRead(result.clone())
    );
    for (client, sender) in [(&mut author, true), (&mut reader, false)] {
        let page = updates(client, 0, 3);
        assert!(page.has_more);
        for (index, event) in page.events.iter().enumerate() {
            let row = message(event);
            if sender {
                assert_eq!(row.author_summary.unwrap().read, u32::from(index != 1));
                assert!(row.my_receipt.is_none());
            } else {
                assert_eq!(row.my_receipt.unwrap().read_at.is_some(), index != 1);
                assert!(row.author_summary.is_none());
            }
        }
        let page = updates(client, 3, 3);
        assert_eq!(page.through_seq, 6);
        assert!(!page.has_more);
        for event in page.events {
            assert_eq!(next(client).await, event);
            let Some(Update::Receipt(change)) = event.update else {
                panic!("Expected receipt")
            };
            assert_eq!(change.author_summary.is_some(), sender);
            assert_eq!(change.receipt.unwrap().user_id, USERS[0].id);
        }
        expect_no_event(client).await;
    }
    assert_eq!(reader.request(readers(1)), Err(ErrorCode::PermissionDenied));
    let Response::ListReaders(list) = author.request(readers(1)).unwrap() else {
        panic!("Expected readers")
    };
    assert_eq!(list.summary.unwrap().read, 1);
    assert_eq!(list.readers.len(), 1);
    assert_eq!(list.readers[0].user.as_ref().unwrap().user_id, USERS[0].id);
    assert_eq!(Some(list.readers[0].read_at), result.receipts[1].read_at);
    assert_eq!(updates(&mut other, 0, 256), updates(&mut reader, 0, 256));
}

#[tokio::test]
async fn self_delete_is_account_scoped_and_unsend_erases_both_copies_without_resurrection() {
    let server = crate::demo::server();
    let mut author = push_client(&server, 0);
    let mut reader = push_client(&server, 1);
    let original = text_request();
    let sent = author.request(original.clone()).unwrap();
    reader.request(read(&[1])).unwrap();
    let operation = delete(&[1], false);
    let deleted_once = author.request(operation.clone()).unwrap();
    assert_eq!(author.request(operation.clone()).unwrap(), deleted_once);
    assert_eq!(author.request(delete(&[1], false)).unwrap(), deleted_once);
    let Request::DeleteMessages(mut conflict) = operation else {
        unreachable!()
    };
    conflict.for_everyone = true;
    assert_eq!(
        author.request(Request::DeleteMessages(conflict)),
        Err(ErrorCode::IdempotencyMismatch)
    );
    assert_eq!(author.request(readers(1)), Err(ErrorCode::NotFound));
    // Delivery was queued before deletion. Its payload must still obey the current visibility.
    deleted(&next(&mut author).await, 1);
    assert!(matches!(
        next(&mut author).await.update,
        Some(Update::Suppressed(_))
    ));
    deleted(&next(&mut author).await, 1);
    expect_no_event(&mut author).await;
    assert_eq!(message(&next(&mut reader).await).sender_id, USERS[0].id);
    assert!(matches!(
        next(&mut reader).await.update,
        Some(Update::Receipt(_))
    ));
    expect_no_event(&mut reader).await;
    let (mut mobile, _) = android_login(&server, Uuid::new_v4());
    let history = updates(&mut mobile, 0, 10);
    assert_eq!(history.through_seq, 3);
    deleted(&history.events[0], 1);
    deleted(&history.events[2], 1);
    author.request(text_request()).unwrap();
    let left = next(&mut author).await;
    let right = next(&mut reader).await;
    assert_eq!(left.sync_seq, 4);
    assert_eq!(right.sync_seq, 3);
    assert_eq!(message(&left).key.unwrap().message_id, 2);
    assert_eq!(message(&right).key, message(&left).key);
    assert_eq!(
        reader.request(delete(&[1], true)),
        Err(ErrorCode::PermissionDenied)
    );
    author.request(delete(&[1], true)).unwrap();
    deleted(&next(&mut reader).await, 1);
    expect_no_event(&mut author).await;
    assert_eq!(reader.request(read(&[1])), Err(ErrorCode::NotFound));
    assert_eq!(reader.request(delivered(&[1])), Err(ErrorCode::NotFound));
    assert_eq!(author.request(original.clone()).unwrap(), sent);
    let Request::SendMessage(mut changed) = original else {
        unreachable!()
    };
    changed.body = Some(pb::MessageBody {
        content: Some(pb::message_body::Content::Text(pb::TextContent {
            text: "Changed".into(),
            mentions: vec![],
        })),
    });
    assert_eq!(
        author.request(Request::SendMessage(changed)),
        Err(ErrorCode::IdempotencyMismatch)
    );
    let mut reconnected = logged_in(server, 1);
    let page = updates(&mut reconnected, 0, 10);
    deleted(&page.events[0], 1);
    assert!(matches!(page.events[1].update, Some(Update::Suppressed(_))));
    deleted(&page.events[3], 1);
    assert_eq!(page.through_seq, 4);
    assert_eq!(message(&page.events[2]).key.unwrap().message_id, 2);
}

#[test]
fn validate_entire_batch_and_authentication_before_mutating() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server.clone(), 1);
    let mut guest = guest(server);
    alice.request(text_request()).unwrap();
    bob.request(text_request()).unwrap();
    for operation in [read(&[1]), delivered(&[1]), delete(&[1], true), readers(1)] {
        assert_eq!(guest.request(operation), Err(ErrorCode::Unauthenticated));
    }
    for ids in [vec![], vec![1, 1], vec![0], vec![-1], (1..=257).collect()] {
        for request in [read(&ids), delivered(&ids), delete(&ids, false)] {
            assert_eq!(bob.request(request), Err(ErrorCode::InvalidArgument));
        }
    }
    for request in [read(&[1, 2]), delivered(&[1, 2]), delete(&[2, 1], true)] {
        assert_eq!(bob.request(request), Err(ErrorCode::PermissionDenied));
    }
    for request in [read(&[1, 3]), delivered(&[1, 3]), delete(&[1, 3], false)] {
        assert_eq!(bob.request(request), Err(ErrorCode::NotFound));
    }
    let Request::DeleteMessages(mut invalid) = delete(&[1], false) else {
        unreachable!()
    };
    invalid.conversation_id += 1;
    assert_eq!(
        bob.request(Request::DeleteMessages(invalid.clone())),
        Err(ErrorCode::PermissionDenied)
    );
    invalid.operation_id.clear();
    assert_eq!(
        bob.request(Request::DeleteMessages(invalid)),
        Err(ErrorCode::InvalidArgument)
    );
    let page = updates(&mut bob, 0, 10);
    assert_eq!(page.through_seq, 2);
    assert_eq!(
        message(&page.events[0]).my_receipt.unwrap().delivered_at,
        None
    );
    assert_eq!(message(&page.events[1]).sender_id, USERS[1].id);
}

#[test]
fn concurrent_read_reports_preserve_first_timestamp_and_emit_one_event_per_account() {
    let server = crate::demo::server();
    let mut author = logged_in(server.clone(), 1);
    let mut reader = logged_in(server.clone(), 0);
    let (mut mobile, _) = android_login(&server, Uuid::new_v4());
    author.request(text_request()).unwrap();
    let barrier = Barrier::new(2);
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            barrier.wait();
            reader.request(read(&[1]))
        });
        barrier.wait();
        let second = mobile.request(read(&[1]));
        (first.join().unwrap().unwrap(), second.unwrap())
    });
    assert_eq!(first, second);
    assert_eq!(updates(&mut author, 0, 10).through_seq, 2);
    assert_eq!(updates(&mut reader, 0, 10).through_seq, 2);
    assert_eq!(updates(&mut mobile, 0, 10).through_seq, 2);
}
