//! Serialize each user's edits on the public profile, including the first edit.
use super::database::{connection, unavailable};
use aws_lc_rs::digest;
use mysql::{prelude::Queryable, Pool, TxOpts};
use ripple_wire::rl::{ErrorCode, UpdateProfileRequest, User};
use rl_runtime::Wire;

type Result<T> = std::result::Result<T, ErrorCode>;

pub(crate) fn decode(id: i32, data: Option<Vec<u8>>) -> Result<User> {
    let Some(bytes) = data else {
        return Ok(User {
            user_id: id,
            nickname: if id == crate::service::bot::ID {
                crate::service::bot::NAME.to_owned()
            } else {
                format!("Ripple {id}")
            },
            revision: 1,
            ..Default::default()
        });
    };
    let profile = User::decode(&*bytes).map_err(|_| ErrorCode::Internal)?;
    if profile.user_id != id || profile.revision < 1 {
        return Err(ErrorCode::Internal);
    }
    Ok(profile)
}

pub(crate) fn get(conn: &mut impl Queryable, id: i32) -> Result<User> {
    decode(
        id,
        conn.exec_first("SELECT profile FROM ripple_profiles WHERE user_id=?", (id,))
            .map_err(unavailable)?,
    )
}

pub(crate) struct Change {
    pub profile: User,
    pub contacts: Vec<i32>,
    pub members: Vec<i32>,
}

pub(crate) fn save(
    pool: &Pool,
    id: i32,
    input: &UpdateProfileRequest,
    image: Option<ripple_wire::rl::FileInfo>,
) -> Result<Change> {
    let hash = digest::digest(
        &digest::SHA256,
        &input.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
    );
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    let _: i32 = tx
        .exec_first(
            "SELECT user_id FROM ripple_accounts WHERE user_id=? FOR SHARE",
            (id,),
        )
        .map_err(unavailable)?
        .ok_or(ErrorCode::Unauthenticated)?;
    // The service has no UPDATE privilege on credentials. Upsert before the first
    // consistent read so concurrent first edits also lock the same profile row.
    let initial = decode(id, None)?;
    tx.exec_drop(
        "INSERT INTO ripple_profiles(user_id,nickname,profile) VALUES(?,?,?)
         ON DUPLICATE KEY UPDATE user_id=user_id",
        (
            id,
            &initial.nickname,
            initial.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
        ),
    )
    .map_err(unavailable)?;
    let mut profile = get(&mut tx, id)?;
    let prior: Option<Vec<u8>> = tx
        .exec_first(
            "SELECT request_digest FROM ripple_profile_operations WHERE user_id=? AND operation_id=?",
            (id, &input.operation_id),
        )
        .map_err(unavailable)?;
    if let Some(saved) = prior {
        if saved != hash.as_ref() {
            return Err(ErrorCode::IdempotencyMismatch);
        }
        return Ok(Change {
            profile,
            contacts: vec![],
            members: vec![],
        });
    }
    if let Some(name) = &input.nickname {
        profile.nickname = name.trim().to_owned();
    }
    if let Some(bio) = &input.bio {
        profile.bio = bio.trim().to_owned();
    }
    if let Some(file) = &input.avatar_file_id {
        profile.avatar_file_id.clone_from(file);
        profile.avatar = image;
    }
    profile.revision = profile.revision.checked_add(1).ok_or(ErrorCode::Internal)?;
    tx.exec_drop(
        "UPDATE ripple_profiles SET nickname=?,profile=? WHERE user_id=?",
        (
            &profile.nickname,
            profile.encode_to_vec().map_err(|_| ErrorCode::Internal)?,
            id,
        ),
    )
    .map_err(unavailable)?;
    tx.exec_drop(
        "INSERT INTO ripple_profile_operations(user_id,operation_id,request_digest) VALUES(?,?,?)",
        (id, &input.operation_id, hash.as_ref()),
    )
    .map_err(unavailable)?;
    let mut contacts = tx
        .exec(
            "SELECT IF(applicant_id=?,target_id,applicant_id) FROM ripple_contacts
             WHERE (applicant_id=? OR target_id=?) AND state IN (1,2)",
            (id, id, id),
        )
        .map_err(unavailable)?;
    contacts.push(id);
    let members = tx
        .exec(
            "SELECT DISTINCT b.user_id FROM ripple_group_periods a
             JOIN ripple_group_periods b ON a.group_id=b.group_id
             WHERE a.user_id=? AND a.until_id IS NULL AND b.until_id IS NULL",
            (id,),
        )
        .map_err(unavailable)?;
    tx.commit().map_err(unavailable)?;
    Ok(Change {
        profile,
        contacts,
        members,
    })
}
