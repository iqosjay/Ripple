use super::*;
use mysql::prelude::Queryable;

#[test]
#[ignore = "requires an isolated local MySQL database with migrations 0003, 0007 and 0008"]
fn mysql_contacts_require_an_explicit_recipient_decision() {
    assert!(std::env::var("RIPPLE_MYSQL_URL")
        .unwrap()
        .ends_with("/ripple_group_test"));
    let pool = database::open().unwrap();
    let new_user = || {
        let mut conn = pool.get_conn().unwrap();
        let key = [
            Uuid::new_v4().as_bytes().as_slice(),
            Uuid::new_v4().as_bytes().as_slice(),
        ]
        .concat();
        conn.exec_drop(
            "INSERT INTO ripple_accounts(email_key,email_sealed,created_ms,password_hash) VALUES (?,?,?,?)",
            (
                &key,
                &key,
                unix_millis(),
                super::super::password::hash(&key).unwrap(),
            ),
        )
        .unwrap();
        i32::try_from(conn.last_insert_id()).unwrap()
    };
    let a = new_user();
    let b = new_user();
    let c = new_user();
    let rpc = |uid, request| contact_service::request(&pool, uid, request);
    let submit = |target_id| {
        Request::RequestContact(pb::RequestContactRequest {
            target_id,
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
        })
    };
    let list = |uid| {
        let Response::ListContacts(reply) =
            rpc(uid, Request::ListContacts(Default::default())).unwrap()
        else {
            panic!()
        };
        reply.contacts
    };
    assert_eq!(Err(ErrorCode::InvalidArgument), rpc(a, submit(a)));
    assert_eq!(Err(ErrorCode::NotFound), rpc(a, submit(i32::MAX)));
    let invite = submit(b);
    let result = rpc(a, invite.clone()).unwrap();
    assert_eq!(Ok(result), rpc(a, invite));
    assert_eq!(Err(ErrorCode::Conflict), rpc(b, submit(a)));
    let incoming = list(b);
    assert_eq!(1, incoming.len());
    assert_eq!(a, incoming[0].peer.as_ref().unwrap().user_id);
    assert!(list(c).is_empty());
    let decide = |application_id, accept| {
        Request::DecideContact(pb::DecideContactRequest {
            application_id,
            accept: Some(accept),
            operation_id: Uuid::new_v4().as_bytes().to_vec(),
        })
    };
    let id = incoming[0].application_id;
    let reject = decide(id, false);
    assert_eq!(Err(ErrorCode::NotFound), rpc(c, reject.clone()));
    assert_eq!(Err(ErrorCode::NotFound), rpc(a, reject.clone()));
    rpc(b, reject).unwrap();
    assert!(list(a).is_empty() && list(b).is_empty());
    rpc(a, submit(b)).unwrap();
    let approve = decide(list(b)[0].application_id, true);
    let result = rpc(b, approve.clone()).unwrap();
    assert_eq!(Ok(result), rpc(b, approve));
    assert_eq!(pb::ContactState::Accepted as i32, list(a)[0].state);
    assert_eq!(pb::ContactState::Accepted as i32, list(b)[0].state);
}
