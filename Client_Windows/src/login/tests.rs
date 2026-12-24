use super::*;
use ripple_wire::read_frame;
use tokio::io::duplex;

fn account(user_id: i32) -> pb::Account {
    pb::Account {
        email: "test@example.invalid".into(),
        profile: Some(pb::User {
            user_id,
            ..Default::default()
        }),
    }
}

fn login(registered: bool) -> pb::LoginResponse {
    pb::LoginResponse {
        registered,
        session: Some(pb::Session {
            account: Some(account(10_000)),
            ..Default::default()
        }),
    }
}

fn profile(user_id: i32) -> Response {
    Response::GetProfile(pb::GetProfileResponse {
        account: Some(account(user_id)),
    })
}

fn synthetic_input() -> io::Result<String> {
    Ok(format!("{:06}", Uuid::new_v4().as_u128() % 1_000_000))
}

#[tokio::test]
async fn retries_login_with_same_challenge_and_logs_out_even_on_profile_mismatch() {
    for (registered, user_id) in [(true, 10_000), (false, 10_000), (false, 10_001)] {
        let (mut stream, mut server) = duplex(4096);
        let challenge_id = Uuid::new_v4().as_bytes().to_vec();
        let replies = [
            (
                Method::SendEmailCode,
                Response::SendEmailCode(pb::SendEmailCodeResponse {
                    challenge_id: challenge_id.clone(),
                    ..Default::default()
                }),
            ),
            (
                Method::Login,
                Response::Error(pb::Error {
                    code: pb::ErrorCode::InvalidCode as i32,
                    ..Default::default()
                }),
            ),
            (Method::Login, Response::Login(login(registered))),
            (Method::GetProfile, profile(user_id)),
            (Method::Logout, Response::Logout(pb::LogoutResponse {})),
        ];
        let mut operations = std::collections::HashSet::new();
        let responder = async {
            for (request_id, (method, payload)) in (3..).zip(replies) {
                let frame = read_frame(&mut server).await.unwrap().unwrap();
                assert_eq!(frame.request_id, request_id);
                assert_eq!(frame.method(), method);
                let Some(Packet::Request(request)) = frame.packet else {
                    panic!("expected request");
                };
                match request.payload.unwrap() {
                    Request::SendEmailCode(issue) => {
                        assert!(operations.insert(issue.operation_id));
                    }
                    Request::Login(attempt) => {
                        assert!(operations.insert(attempt.operation_id));
                        assert_eq!(attempt.challenge_id, challenge_id);
                        assert_eq!(attempt.code.len(), 6);
                    }
                    Request::GetProfile(_) | Request::Logout(_) => {}
                    _ => panic!("unexpected request"),
                }
                write_frame(
                    &mut server,
                    &pb::Frame {
                        version: VERSION,
                        request_id,
                        r#type: pb::PacketType::Response as i32,
                        method: method as i32,
                        packet: Some(Packet::Response(pb::Response {
                            payload: Some(payload),
                        })),
                    },
                )
                .await
                .unwrap();
            }
        };
        let caller = async {
            let mut client = Client {
                stream: &mut stream,
                heartbeat: Duration::from_secs(30),
                next_id: 3,
            };
            let email = "Test@example.invalid";
            let result = client.sign_in(email, synthetic_input).await.unwrap();
            assert_eq!(result.registered, registered);
            let checked = client.verify_and_logout(email, result).await;
            assert_eq!(checked.is_ok(), user_id == 10_000);
        };
        timeout(Duration::from_secs(3), async {
            tokio::join!(responder, caller);
        })
        .await
        .unwrap();
    }
}
