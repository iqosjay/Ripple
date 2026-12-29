//! Serialize each user's edits on the public profile, including the first edit.
use super::database::{connection, unavailable};
use crate::session::{DurableSessions, Identity};
use aws_lc_rs::digest::{digest, Digest, SHA256};
use mysql::{prelude::Queryable, Pool, Transaction, TxOpts};
use ripple_wire::rl::{ErrorCode, FileInfo, UpdateProfileRequest, User};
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
    let profile = User::decode(&bytes).map_err(|_| ErrorCode::Internal)?;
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

mod edit {
    include!(concat!(env!("OUT_DIR"), "/profile_edit_v1.rs"));
}

const METHOD: &str = "updateProfile";
const DIGEST_V1: u32 = 1;
const _: () = {
    assert!(edit::LAYER == 1);
    assert!(edit::ProfileEditField::ID == 0x44387ccc);
    assert!(edit::ProfileEditIntent::ID == 0xfe890985);
};

fn intent(input: &UpdateProfileRequest) -> edit::ProfileEditIntent {
    let fields = [
        input.nickname.as_deref().map(str::as_bytes),
        input.avatar_file_id.as_deref(),
        input.bio.as_deref().map(str::as_bytes),
        input.gender.as_deref().map(str::as_bytes),
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(slot, field)| {
        field.map(|bytes| edit::ProfileEditField {
            slot: slot as u32,
            data: bytes.to_owned(),
        })
    })
    .collect();
    edit::ProfileEditIntent { fields }
}

fn fingerprint(input: &UpdateProfileRequest) -> Result<Digest> {
    let bytes = intent(input)
        .encode_to_vec()
        .map_err(|_| ErrorCode::Internal)?;
    Ok(digest(&SHA256, &bytes))
}

fn match_operation(saved: (u32, Vec<u8>), hash: Digest) -> Result<()> {
    if saved.0 != DIGEST_V1 {
        return Err(ErrorCode::Internal);
    }
    if saved.1 != hash.as_ref() {
        return Err(ErrorCode::IdempotencyMismatch);
    }
    Ok(())
}

fn apply_text(profile: &mut User, edit: &UpdateProfileRequest) {
    for (target, value) in [
        (&mut profile.nickname, &edit.nickname),
        (&mut profile.bio, &edit.bio),
        (&mut profile.gender, &edit.gender),
    ] {
        if let Some(value) = value {
            *target = value.trim().to_owned();
        }
    }
}

pub(crate) fn save(
    pool: &Pool,
    identity: &Identity,
    input: &UpdateProfileRequest,
    owned_avatar: impl FnOnce(&mut Transaction<'_>, &[u8]) -> Result<FileInfo>,
) -> Result<User> {
    let id = identity.key.user_id;
    let hash = fingerprint(input)?;
    let mut conn = connection(pool)?;
    let mut tx = conn
        .start_transaction(TxOpts::default())
        .map_err(unavailable)?;
    tx.exec_first::<i32, _, _>(
        "SELECT user_id FROM ripple_accounts WHERE user_id=? FOR SHARE",
        (id,),
    )
    .map_err(unavailable)?
    .ok_or(ErrorCode::Unauthenticated)?;

    // Take the same exclusive row lock even on concurrent first edits. No consistent
    // read may establish an older snapshot before this lock has been acquired.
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
    let prior = tx
        .exec_first(
            "SELECT digest_version, request_digest FROM ripple_profile_operations
             WHERE user_id=? AND method=? AND operation_id=?",
            (id, METHOD, &input.operation_id),
        )
        .map_err(unavailable)?;
    if let Some(saved) = prior {
        match_operation(saved, hash)?;
        DurableSessions::verify_session(&mut tx, identity)?;
        // Replays observe the current profile, even if the old avatar was removed.
        return Ok(profile);
    }
    apply_text(&mut profile, input);
    if let Some(file) = &input.avatar_file_id {
        profile.avatar = if file.is_empty() {
            None
        } else {
            Some(owned_avatar(&mut tx, file)?)
        };
        profile.avatar_file_id.clone_from(file);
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
        "INSERT INTO ripple_profile_operations(user_id,method,operation_id,digest_version,request_digest)
         VALUES(?,?,?,?,?)",
        (id, METHOD, &input.operation_id, DIGEST_V1, hash.as_ref()),
    )
    .map_err(unavailable)?;
    tx.exec_drop(
        "INSERT INTO ripple_profile_outbox(subject_id,revision) VALUES(?,?)",
        (id, profile.revision),
    )
    .map_err(unavailable)?;
    DurableSessions::verify_session(&mut tx, identity)?;
    tx.commit().map_err(unavailable)?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn frozen_intent_bytes_and_digest_ignore_transport_identity() {
        let mut patch = UpdateProfileRequest {
            gender: Some("自定义".into()),
            ..Default::default()
        };
        assert_eq!(
            hex(&intent(&patch).encode_to_vec().unwrap()),
            "850989fe15c4b51c01000000cc7c38440300000009e887aae5ae9ae4b9890000"
        );
        let hash = fingerprint(&patch).unwrap();
        assert_eq!(
            hex(hash.as_ref()),
            "53946f5fe272d151d8d7d03716a37206a91d703860c3af25baedd541556f3509"
        );
        patch.operation_id = uuid::Uuid::new_v4().as_bytes().to_vec();
        assert_eq!(hash.as_ref(), fingerprint(&patch).unwrap().as_ref());
        assert_eq!(
            match_operation((2, hash.as_ref().to_owned()), hash),
            Err(ErrorCode::Internal)
        );
        for value in [None, Some("".into()), Some(" 自定义 ".into())] {
            patch.gender = value;
            assert_eq!(
                match_operation(
                    (DIGEST_V1, hash.as_ref().to_owned()),
                    fingerprint(&patch).unwrap()
                ),
                Err(ErrorCode::IdempotencyMismatch)
            );
        }
    }

    #[test]
    fn every_presence_mask_has_distinct_slots_even_for_empty_values() {
        for mask in 0u32..16 {
            let patch = UpdateProfileRequest {
                nickname: (mask & 1 != 0).then(|| "Kai".into()),
                avatar_file_id: (mask & 2 != 0).then(Vec::new),
                bio: (mask & 4 != 0).then(String::new),
                gender: (mask & 8 != 0).then(String::new),
                ..Default::default()
            };
            let fields = intent(&patch).fields;
            assert_eq!(
                fields.iter().map(|field| field.slot).collect::<Vec<_>>(),
                (0..4)
                    .filter(|slot| mask & (1 << slot) != 0)
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn current_profile_is_patched_only_where_requested() {
        let mut user = decode(10000, None).unwrap();
        assert_eq!(user.gender, "");
        let mut edit = UpdateProfileRequest {
            gender: Some(" 自 定义　".into()),
            ..Default::default()
        };
        apply_text(&mut user, &edit);
        edit.gender = None;
        edit.nickname = Some("Kai".into());
        apply_text(&mut user, &edit);
        assert_eq!(user.gender, "自 定义");
        edit.gender = Some("　 ".into());
        apply_text(&mut user, &edit);
        assert_eq!(user.gender, "");
        assert_eq!(user.nickname, "Kai");
    }
}
