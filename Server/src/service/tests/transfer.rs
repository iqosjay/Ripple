use super::*;
use aws_lc_rs::digest;
use ripple_wire::pb::{download_chunk_request::Source, message_body::Content};

const CHUNK: usize = 65_536;

fn declaration(bytes: &[u8], mime: &str) -> pb::BeginUploadRequest {
    pb::BeginUploadRequest {
        operation_id: Uuid::new_v4().as_bytes().to_vec(),
        purpose: pb::FilePurpose::Chat as i32,
        name: "attachment".into(),
        mime_type: mime.into(),
        size_bytes: bytes.len() as u64,
        sha256: digest::digest(&digest::SHA256, bytes).as_ref().to_vec(),
    }
}

fn begin(client: &mut Client, input: &pb::BeginUploadRequest) -> pb::BeginUploadResponse {
    let Response::BeginUpload(result) =
        client.request(Request::BeginUpload(input.clone())).unwrap()
    else {
        panic!("Expected upload");
    };
    assert!(valid_id(&result.upload_id));
    assert_eq!(result.chunk_bytes as usize, CHUNK);
    result
}

fn chunk(id: &[u8], offset: u64, bytes: &[u8]) -> Request {
    Request::UploadChunk(pb::UploadChunkRequest {
        upload_id: id.to_vec(),
        offset,
        data: bytes.to_vec(),
    })
}

fn finish(id: &[u8]) -> Request {
    Request::FinishUpload(pb::FinishUploadRequest {
        upload_id: id.to_vec(),
    })
}

fn cancel(id: &[u8]) -> Request {
    Request::CancelUpload(pb::CancelUploadRequest {
        upload_id: id.to_vec(),
    })
}

fn progress(id: &[u8]) -> Request {
    Request::GetUpload(pb::GetUploadRequest {
        upload_id: id.to_vec(),
    })
}

fn send(body: Content) -> Request {
    Request::SendMessage(pb::SendMessageRequest {
        conversation_id: CHAT_ID,
        client_message_id: Uuid::new_v4().as_bytes().to_vec(),
        body: Some(pb::MessageBody {
            content: Some(body),
        }),
    })
}

#[test]
fn uploads_are_bounded_and_private_and_only_matching_retries_can_append() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server.clone(), 1);
    let mut guest = guest(server.clone());
    let data = vec![21; CHUNK + 3];
    let input = declaration(&data, "audio/ogg");
    let id = begin(&mut alice, &input).upload_id;
    let part = chunk(&id, 0, &data[..CHUNK]);
    for request in [progress(&id), part.clone(), finish(&id), cancel(&id)] {
        assert_eq!(
            guest.request(request.clone()),
            Err(ErrorCode::Unauthenticated)
        );
        assert_eq!(bob.request(request), Err(ErrorCode::NotFound));
    }
    assert_eq!(alice.request(finish(&id)), Err(ErrorCode::ChunkOffset));
    assert_eq!(
        alice.request(chunk(&id, 0, &[21])),
        Err(ErrorCode::ChunkOffset)
    );
    assert_eq!(
        alice.request(chunk(&id, u64::MAX, &[21])),
        Err(ErrorCode::ChunkOffset)
    );
    let first = alice.request(part.clone()).unwrap();
    assert_eq!(alice.request(part).unwrap(), first);
    assert_eq!(
        alice.request(chunk(&id, 0, &vec![1; CHUNK])),
        Err(ErrorCode::IdempotencyMismatch)
    );
    let mut changed = input.clone();
    changed.name.push('2');
    assert_eq!(
        alice.request(Request::BeginUpload(changed)),
        Err(ErrorCode::IdempotencyMismatch)
    );

    let mut alice = logged_in(server, 0);
    let resumed = begin(&mut alice, &input);
    assert_eq!(resumed.upload_id, id);
    assert_eq!(resumed.next_offset, CHUNK as u64);
    alice
        .request(chunk(&id, CHUNK as u64, &data[CHUNK..]))
        .unwrap();
    let Response::FinishUpload(done) = alice.request(finish(&id)).unwrap() else {
        panic!()
    };
    assert_eq!(
        alice.request(finish(&id)).unwrap(),
        Response::FinishUpload(done.clone())
    );
    let Response::GetUpload(status) = alice.request(progress(&id)).unwrap() else {
        panic!()
    };
    assert!(status.completed.is_some());
    assert_eq!(status.completed, done.file);
    assert_eq!(begin(&mut alice, &input).next_offset, data.len() as u64);
    assert_eq!(alice.request(cancel(&id)), Err(ErrorCode::Conflict));
}

#[test]
fn invalid_metadata_digest_and_quota_cannot_publish_files() {
    let mut alice = logged_in(crate::demo::server(), 0);
    let valid = declaration(&[1, 2], "image/jpeg");
    let mut request = valid.clone();
    request.size_bytes = 16 * 1024 * 1024 + 1;
    assert_eq!(
        alice.request(Request::BeginUpload(request)),
        Err(ErrorCode::FileTooLarge)
    );
    for invalid in [
        pb::BeginUploadRequest {
            purpose: pb::FilePurpose::GroupAvatar as i32,
            ..valid.clone()
        },
        pb::BeginUploadRequest {
            name: "../x".into(),
            ..valid.clone()
        },
        pb::BeginUploadRequest {
            mime_type: "video/mp4".into(),
            ..valid.clone()
        },
        pb::BeginUploadRequest {
            name: "round.mp4".into(),
            mime_type: "application/octet-stream".into(),
            ..valid.clone()
        },
        pb::BeginUploadRequest {
            sha256: vec![],
            ..valid.clone()
        },
    ] {
        assert_eq!(
            alice.request(Request::BeginUpload(invalid)),
            Err(ErrorCode::InvalidArgument)
        );
    }
    let id = begin(&mut alice, &valid).upload_id;
    alice.request(chunk(&id, 0, &[3, 4])).unwrap();
    assert_eq!(alice.request(finish(&id)), Err(ErrorCode::DigestMismatch));
    for _ in 1..4 {
        begin(&mut alice, &declaration(&[1], "audio/webm"));
    }
    assert_eq!(
        alice.request(Request::BeginUpload(declaration(&[1], "audio/webm"))),
        Err(ErrorCode::Unavailable)
    );
    alice.request(cancel(&id)).unwrap();
    assert_eq!(alice.request(progress(&id)), Err(ErrorCode::NotFound));
    assert_ne!(begin(&mut alice, &valid).upload_id, id);
}

fn media_body(file: pb::FileInfo) -> Content {
    match file.mime_type.as_str() {
        "image/jpeg" => Content::Image(pb::ImageContent {
            image: Some(file),
            thumbnail: None,
            width: 40,
            height: 60,
        }),
        "audio/mp4" => Content::Audio(pb::AudioContent {
            file: Some(file),
            duration_ms: 2000,
        }),
        "video/mp4" => Content::File(file),
        _ => panic!("Unexpected fixture type"),
    }
}

#[tokio::test]
async fn media_pushes_are_deduplicated_and_downloads_require_a_matching_message() {
    let server = crate::demo::server();
    let mut alice = push_client(&server, 0);
    let mut bob = push_client(&server, 1);
    let mut guest = guest(server);
    for (mime, seq) in [("image/jpeg", 1), ("audio/mp4", 2), ("video/mp4", 3)] {
        let bytes = [1, 2, 3, 4, 5];
        let mut input = declaration(&bytes, mime);
        if mime == "video/mp4" {
            input.name = "round.mp4".into();
        }
        let id = begin(&mut alice, &input).upload_id;
        alice.request(chunk(&id, 0, &bytes)).unwrap();
        let Response::FinishUpload(result) = alice.request(finish(&id)).unwrap() else {
            panic!()
        };
        let file = result.file.unwrap();
        let wrong_kind = if mime == "video/mp4" {
            Content::Audio(pb::AudioContent {
                file: Some(file.clone()),
                duration_ms: 2000,
            })
        } else {
            Content::File(file.clone())
        };
        assert_eq!(
            alice.request(send(wrong_kind)),
            Err(ErrorCode::InvalidArgument)
        );
        let media = send(media_body(file.clone()));
        assert_eq!(bob.request(media.clone()), Err(ErrorCode::PermissionDenied));
        let ack = alice.request(media.clone()).unwrap();
        assert_eq!(alice.request(media).unwrap(), ack);
        let pushed = tokio::time::timeout(Duration::from_secs(1), bob.next_event())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pushed.sync_seq, seq);
        let Response::GetUpdates(history) = bob
            .request(Request::GetUpdates(pb::GetUpdatesRequest {
                after_seq: seq - 1,
                limit: 1,
            }))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(history.events, vec![pushed]);
        let mut download = pb::DownloadChunkRequest {
            file_id: file.file_id.clone(),
            offset: 0,
            length: 3,
            source: None,
        };
        assert_eq!(
            guest.request(Request::DownloadChunk(download.clone())),
            Err(ErrorCode::Unauthenticated)
        );
        assert_eq!(
            bob.request(Request::DownloadChunk(download.clone())),
            Err(ErrorCode::PermissionDenied)
        );
        download.source = Some(Source::Message(pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: seq,
        }));
        assert_eq!(
            bob.request(Request::DownloadChunk(download.clone()))
                .unwrap(),
            Response::DownloadChunk(pb::DownloadChunkResponse {
                offset: 0,
                data: vec![1, 2, 3],
                eof: false
            })
        );
        download.offset = 3;
        assert_eq!(
            alice
                .request(Request::DownloadChunk(download.clone()))
                .unwrap(),
            Response::DownloadChunk(pb::DownloadChunkResponse {
                offset: 3,
                data: vec![4, 5],
                eof: true
            })
        );
        download.file_id = Uuid::new_v4().as_bytes().to_vec();
        assert_eq!(
            bob.request(Request::DownloadChunk(download)),
            Err(ErrorCode::PermissionDenied)
        );
        let mut fake = file.clone();
        fake.name = "changed".into();
        assert_eq!(
            alice.request(send(media_body(fake))),
            Err(ErrorCode::InvalidArgument)
        );
    }
    expect_no_event(&mut bob).await;
}

fn upload_image(
    client: &mut Client,
    bytes: &[u8],
    purpose: pb::FilePurpose,
) -> Result<pb::FileInfo, ErrorCode> {
    let mut input = declaration(bytes, "image/jpeg");
    input.purpose = purpose as i32;
    let id = begin(client, &input).upload_id;
    client.request(chunk(&id, 0, bytes))?;
    let Response::FinishUpload(result) = client.request(finish(&id))? else {
        panic!("Expected uploaded file")
    };
    Ok(result.file.unwrap())
}

#[test]
fn deletion_revokes_only_the_matching_attachment_reference_on_every_chunk() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server, 1);
    let image = upload_image(&mut alice, &[1, 2, 3], pb::FilePurpose::Chat).unwrap();
    for _ in 0..2 {
        alice.request(send(media_body(image.clone()))).unwrap();
    }
    let download = |message_id, offset| {
        Request::DownloadChunk(pb::DownloadChunkRequest {
            file_id: image.file_id.clone(),
            offset,
            length: 1,
            source: Some(Source::Message(pb::MessageKey {
                conversation_id: CHAT_ID,
                message_id,
            })),
        })
    };
    bob.request(download(1, 0)).unwrap();
    bob.request(receipts::delete(&[1], false)).unwrap();
    assert_eq!(bob.request(download(1, 1)), Err(ErrorCode::NotFound));
    alice.request(download(1, 1)).unwrap();
    alice.request(receipts::delete(&[1], true)).unwrap();
    assert_eq!(alice.request(download(1, 1)), Err(ErrorCode::NotFound));
    bob.request(download(2, 1)).unwrap();
    alice.request(receipts::delete(&[2], true)).unwrap();
    assert_eq!(bob.request(download(2, 2)), Err(ErrorCode::NotFound));
    assert_eq!(alice.request(download(2, 2)), Err(ErrorCode::NotFound));
}

pub(super) fn single_pixel_jpeg() -> Vec<u8> {
    // A grayscale baseline frame with one DC code and one end-of-block code.
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    bytes.extend([1; 64]);
    bytes.extend([0xff, 0xc0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
    for table in [0, 16] {
        bytes.extend([0xff, 0xc4, 0, 20, table, 1]);
        bytes.extend([0; 16]);
    }
    bytes.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0x3f, 0xff, 0xd9]);
    bytes
}

#[test]
fn avatar_publication_requires_jpeg_limits_matching_owner_purpose_and_current_profile() {
    let server = crate::demo::server();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server, 1);
    let purpose = pb::FilePurpose::UserAvatar;
    let mut invalid = declaration(&[1], "audio/mp4");
    invalid.purpose = purpose as i32;
    assert_eq!(
        alice.request(Request::BeginUpload(invalid.clone())),
        Err(ErrorCode::InvalidArgument)
    );
    invalid.mime_type = "image/jpeg".into();
    invalid.size_bytes = 1_048_577;
    assert_eq!(
        alice.request(Request::BeginUpload(invalid)),
        Err(ErrorCode::FileTooLarge)
    );
    let bytes = single_pixel_jpeg();
    let mut large = bytes.clone();
    large[78..80].copy_from_slice(&2049u16.to_be_bytes());
    for rejected in [&large[..], &[1, 2], &bytes[..bytes.len() - 1]] {
        assert_eq!(
            upload_image(&mut alice, rejected, purpose),
            Err(ErrorCode::InvalidArgument)
        );
    }
    let chat = upload_image(&mut alice, &bytes, pb::FilePurpose::Chat).unwrap();
    let avatar = upload_image(&mut alice, &bytes, purpose).unwrap();
    let assign = |file_id: &[u8]| {
        Request::UpdateProfile(pb::UpdateProfileRequest {
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
            avatar_file_id: Some(file_id.to_vec()),
            nickname: None,
        })
    };
    let download = Request::DownloadChunk(pb::DownloadChunkRequest {
        file_id: avatar.file_id.clone(),
        offset: 0,
        length: CHUNK as u32,
        source: Some(Source::UserId(USERS[0].id)),
    });
    assert_eq!(
        alice.request(assign(&chat.file_id)),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        alice.request(send(media_body(avatar.clone()))),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        bob.request(assign(&avatar.file_id)),
        Err(ErrorCode::PermissionDenied)
    );
    assert_eq!(
        bob.request(download.clone()),
        Err(ErrorCode::PermissionDenied)
    );
    alice.request(assign(&avatar.file_id)).unwrap();
    let Response::DownloadChunk(result) = bob.request(download.clone()).unwrap() else {
        panic!()
    };
    assert_eq!(result.data, bytes);
    assert!(result.eof);
    alice.request(assign(&[])).unwrap();
    assert_eq!(bob.request(download), Err(ErrorCode::PermissionDenied));
}
