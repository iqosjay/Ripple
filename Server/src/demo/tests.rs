use super::*;

fn pending(server: Server, account: usize) -> (Client, pb::LoginRequest) {
    let mut client = Client::new(server);
    client.platform = pb::Platform::WindowsCli as i32;
    let id = Uuid::new_v4();
    let code = random_code().unwrap();
    client.challenge = Some(Challenge {
        account,
        id,
        code: code.clone(),
        deadline: Instant::now() + CODE_TTL,
        attempts: 3,
    });
    (
        client,
        pb::LoginRequest {
            code,
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
            challenge_id: id.as_bytes().to_vec(),
        },
    )
}

fn logged_in(server: Server, account: usize) -> Client {
    let (mut client, login) = pending(server, account);
    let Response::Login(reply) = client.request(Request::Login(login)).unwrap() else {
        panic!("Expected login");
    };
    let session = reply.session.unwrap();
    assert!(session.refresh_token.is_empty() && session.access_token.is_empty());
    assert_eq!(
        session.account.unwrap().profile.unwrap().user_id,
        USERS[account].id
    );
    client
}

#[test]
fn only_the_original_connection_can_redeem_a_live_challenge() {
    let server = Server::default();
    let (mut client, login) = pending(server.clone(), 0);
    let mut other = Client::new(server);
    assert_eq!(
        other.request(Request::Login(login.clone())),
        Err(ErrorCode::InvalidCode)
    );
    client.challenge.as_mut().unwrap().deadline = Instant::now();
    assert_eq!(
        client.request(Request::Login(login)),
        Err(ErrorCode::InvalidCode)
    );
    assert!(client.identity.is_none());
}

#[test]
fn incorrect_codes_exhaust_attempts_and_cannot_unlock_chat() {
    let (mut client, login) = pending(Server::default(), 0);
    let mut wrong = login.clone();
    wrong.code.clear();
    for _ in 0..3 {
        assert_eq!(
            client.request(Request::Login(wrong.clone())),
            Err(ErrorCode::InvalidCode)
        );
    }
    assert_eq!(
        client.request(Request::Login(login)),
        Err(ErrorCode::InvalidCode)
    );
    assert_eq!(
        client.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::Unauthenticated)
    );
}

#[test]
fn retry_is_idempotent_and_replacement_invalidates_previous_session() {
    let server = Server::default();
    let mut alice = logged_in(server.clone(), 0);
    let mut bob = logged_in(server.clone(), 1);
    let request = pb::SendMessageRequest {
        conversation_id: CHAT_ID,
        client_message_id: Uuid::new_v4().as_bytes().to_vec(),
        body: Some(pb::MessageBody {
            content: Some(pb::message_body::Content::Text(pb::TextContent {
                text: "Hello 🌊".into(),
                mentions: Vec::new(),
            })),
        }),
    };
    let sent = alice
        .request(Request::SendMessage(request.clone()))
        .unwrap();
    assert_eq!(alice.request(Request::SendMessage(request)).unwrap(), sent);
    let Response::GetUpdates(page) = bob
        .request(Request::GetUpdates(Default::default()))
        .unwrap()
    else {
        panic!("Expected updates");
    };
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events[0].sync_seq, 1);

    let mut replacement = logged_in(server, 0);
    assert_eq!(
        alice.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::SessionReplaced)
    );
    replacement
        .request(Request::Logout(Default::default()))
        .unwrap();
    assert_eq!(
        replacement.request(Request::GetUpdates(Default::default())),
        Err(ErrorCode::Unauthenticated)
    );
}
