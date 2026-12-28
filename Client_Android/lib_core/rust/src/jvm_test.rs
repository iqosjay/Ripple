//! Opt-in host check of the release Java constructor and callback descriptors.
use super::*;
use jni::{objects::JObject, InitArgsBuilder, JNIVersion, JavaVM};
use pb::{message_body::Content, response::Payload};
use std::{path::PathBuf, process::Command};

fn row(content: Content) -> pb::ChatMessage {
    pb::ChatMessage {
        key: Some(pb::MessageKey {
            conversation_id: 1,
            message_id: 13,
        }),
        client_message_id: vec![1; 16],
        body: Some(pb::MessageBody {
            content: Some(content),
        }),
        created_at: 29,
        sender_id: 19,
        author_summary: Some(pb::ReceiptSummary {
            recipients: 1,
            delivered: 1,
            read: 1,
        }),
        ..Default::default()
    }
}

fn file(mime_type: &str) -> pb::FileInfo {
    pb::FileInfo {
        mime_type: mime_type.into(),
        size_bytes: 1024,
        sha256: vec![2; 32],
        file_id: vec![3; 16],
        ..Default::default()
    }
}

fn history(messages: Vec<pb::ChatMessage>) -> Payload {
    Payload::GetHistory(pb::GetHistoryResponse {
        messages,
        page: Some(pb::PageInfo {
            next_cursor: vec![7],
            has_more: true,
        }),
        has_newer: true,
    })
}

fn fixtures(env: &mut JNIEnv, test: &JObject) -> Result<()> {
    let call = calls::project(
        env,
        pb::CallEvent {
            peer_id: 17,
            ice: None,
            call_id: vec![1; 16],
            kind: 2,
            update: Some(pb::call_event::Update::Signal(pb::Signal {
                sequence: 7,
                content: Some(pb::signal::Content::Candidate(pb::IceCandidate {
                    candidate: "candidate:test".into(),
                    sdp_mid: "audio".into(),
                    sdp_mline_index: Some(2),
                })),
                ..Default::default()
            })),
        },
    )?;
    assert_eq!(env.get_field(&call, "sequence", "J")?.j()?, 7);
    assert_eq!(env.get_field(&call, "line", "I")?.i()?, 2);
    assert_eq!(env.get_field(&call, "type", "I")?.i()?, 5);
    let ice = calls::project_ice(
        env,
        pb::CallIce {
            urls: vec!["turn:one.invalid".into(), "turns:two.invalid".into()],
            username: "fixture".into(),
            credential: "example".into(),
        },
    )?;
    let urls = env
        .call_method(&ice, "getURLs", "()[Ljava/lang/String;", &[])?
        .l()?;
    let urls = jni::objects::JObjectArray::from(urls);
    assert_eq!(env.get_array_length(&urls)?, 2);
    let second = JString::from(env.get_object_array_element(urls, 1)?);
    assert_eq!(String::from(env.get_string(&second)?), "turns:two.invalid");
    for (field, expected) in [("username", "fixture"), ("credential", "example")] {
        let value = JString::from(env.get_field(&ice, field, "Ljava/lang/String;")?.l()?);
        assert_eq!(String::from(env.get_string(&value)?), expected);
    }
    let direct = env
        .get_field(test, "direct", "Lcom/roy/android/ripple/core/DirectReply;")?
        .l()?;
    let group = env
        .get_field(test, "group", "Lcom/roy/android/ripple/core/GroupReply;")?
        .l()?;
    let contacts = env
        .get_field(
            test,
            "contacts",
            "Lcom/roy/android/ripple/core/ContactReply;",
        )?
        .l()?;
    let dialogs = env
        .get_field(test, "dialogs", "Lcom/roy/android/ripple/core/DialogReply;")?
        .l()?;
    let text = "涟音🌊";
    let message = row(Content::Text(pb::TextContent {
        text: text.into(),
        ..Default::default()
    }));
    let item = pb::Conversation {
        peer: Some(pb::conversation::Peer::UserId(37)),
        revision: 6,
        unread_count: 5,
        last_message: Some(message.clone()),
        ..Default::default()
    };
    let list = pb::ListConversationsResponse {
        conversations: vec![item; 129],
        ..Default::default()
    };
    projection::direct(env, &direct, 0, Payload::ListConversations(list))?;
    projection::direct(
        env,
        &direct,
        37,
        history(vec![
            row(Content::Image(pb::ImageContent {
                image: Some(file("image/jpeg")),
                width: 640,
                height: 480,
                ..Default::default()
            })),
            row(Content::Audio(pb::AudioContent {
                file: Some(file("audio/ogg")),
                duration_ms: 1200,
            })),
            row(Content::File(file("video/mp4"))),
        ]),
    )?;
    let user = pb::User {
        user_id: 37,
        nickname: text.into(),
        bio: "个签 🌊".into(),
        revision: 17,
        avatar_file_id: vec![3; 16],
        avatar: Some(file("image/jpeg")),
    };
    projection::contacts(
        env,
        &contacts,
        19,
        Payload::ListContacts(pb::ListContactsResponse {
            contacts: vec![pb::Contact {
                application_id: 51,
                applicant_id: 37,
                target_id: 19,
                peer: Some(user.clone()),
                state: pb::ContactState::Pending as i32,
                ..Default::default()
            }],
            ..Default::default()
        }),
    )?;
    let room = pb::Group {
        group_id: 3,
        join_policy: pb::JoinPolicy::Approval as i32,
        pending_count: 1,
        unread_count: 8,
        description: text.into(),
        ..Default::default()
    };
    projection::group(
        env,
        &group,
        Payload::ListGroups(pb::ListGroupsResponse {
            groups: vec![room.clone()],
            muted_group_ids: vec![3],
            watching: true,
            ..Default::default()
        }),
    )?;
    projection::group(
        env,
        &group,
        Payload::GetGroup(pb::GetGroupResponse {
            group: Some(room),
            avatar_jpeg: vec![1, 2],
            ..Default::default()
        }),
    )?;
    let application = pb::JoinApplication {
        application_id: i64::from(i32::MAX) + 1,
        group_id: 3,
        applicant: Some(user.clone()),
        state: pb::JoinState::Pending as i32,
        ..Default::default()
    };
    projection::group(
        env,
        &group,
        Payload::ListJoinApplications(pb::ListJoinApplicationsResponse {
            applications: vec![application.clone()],
            ..Default::default()
        }),
    )?;
    projection::group(
        env,
        &group,
        Payload::JoinGroup(pb::JoinGroupResponse {
            application: Some(application),
        }),
    )?;
    projection::group(
        env,
        &group,
        Payload::ListMembers(pb::ListMembersResponse {
            members: vec![pb::GroupMember {
                user: Some(user),
                ..Default::default()
            }],
            ..Default::default()
        }),
    )?;
    let mut message = message;
    message.author_summary = Some(pb::ReceiptSummary {
        recipients: 11,
        delivered: 4,
        read: 4,
    });
    projection::group(env, &group, history(vec![message]))?;
    projection::dialogs(
        env,
        &dialogs,
        19,
        Payload::SyncDialogs(pb::SyncDialogsResponse {
            dialogs: vec![
                pb::DialogState {
                    conversation_id: ripple_client_core::conversation(19, 37),
                    draft: text.into(),
                    pinned: true,
                    archived: true,
                    hidden_through: -1,
                    ..Default::default()
                },
                pb::DialogState {
                    conversation_id: 3,
                    muted: true,
                    ..Default::default()
                },
            ],
            more: true,
            ..Default::default()
        }),
    )?;
    env.call_method(test, "verify", "()V", &[])?;
    Ok(())
}

#[test]
#[ignore = "Requires a JDK with JAVA_HOME set"]
fn java_callbacks() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let java = manifest.join("../src/main/java/com/roy/android/ripple/core");
    let out = manifest.join("../build/projection-test");
    let javac = PathBuf::from(std::env::var_os("JAVA_HOME").unwrap()).join("bin/javac");
    let mut command = Command::new(javac);
    command
        .args(["--release", "11", "-encoding", "UTF-8", "-d"])
        .arg(&out);
    for name in [
        "RippleClient",
        "RippleCore",
        "DirectReply",
        "GroupReply",
        "ContactReply",
        "DialogReply",
    ] {
        command.arg(java.join(format!("{name}.java")));
    }
    command.arg(manifest.join("tests/java/ProjectionTest.java"));
    assert!(command.status().unwrap().success());

    let args = InitArgsBuilder::new()
        .version(JNIVersion::V8)
        .option(format!("-Djava.class.path={}", out.display()))
        .option("-Xcheck:jni")
        .build()
        .unwrap();
    let vm = JavaVM::new(args).unwrap();
    let mut env = vm.attach_current_thread().unwrap();
    let test = env
        .new_object("com/roy/android/ripple/core/ProjectionTest", "()V", &[])
        .unwrap();
    let result = fixtures(&mut env, &test);
    if env.exception_check().unwrap() {
        env.exception_describe().unwrap();
        panic!("Java projection failed");
    }
    result.unwrap();
    let invalid = env.byte_array_from_slice(&[255, 128]).unwrap();
    assert!(matches!(
        utf8(&env, invalid, 2),
        Err(Failure(Status::Invalid))
    ));
    let oversize = env.new_byte_array(257).unwrap();
    assert!(matches!(
        bytes(&env, oversize, 256),
        Err(Failure(Status::Invalid))
    ));
}
