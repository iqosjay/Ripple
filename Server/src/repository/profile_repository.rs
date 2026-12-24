//! Keep authentication identities immutable. Store the latest public profile and retry digests.
use std::{collections::HashMap, io};

use aws_lc_rs::digest;
use mysql::{prelude::Queryable, Pool, TxOpts};
use prost::Message;
use ripple_wire::pb::{ErrorCode, UpdateProfileRequest, User};

use super::database::{connection, unavailable};

#[derive(Default)]
pub(crate) struct Profiles {
    current: HashMap<i32, User>,
    operations: HashMap<(i32, Vec<u8>), Vec<u8>>,
    database: Option<Pool>,
}

fn replay(saved: &[u8], digest: &[u8], current: &User) -> Result<User, ErrorCode> {
    if saved != digest {
        return Err(ErrorCode::IdempotencyMismatch);
    }
    // A late retry must never put an obsolete avatar back on screen.
    Ok(current.clone())
}

impl Profiles {
    pub(crate) fn open(database: Pool) -> io::Result<Self> {
        let mut conn = database
            .get_conn()
            .map_err(|_| io::Error::other("Profile database unavailable"))?;
        let rows: Vec<(i32, Vec<u8>)> = conn
            .query("SELECT user_id, profile FROM ripple_demo_profiles")
            .map_err(|_| io::Error::other("Check demo profile migration 0005"))?;
        let mut current = HashMap::new();
        for (id, data) in rows {
            let user =
                User::decode(&*data).map_err(|_| io::Error::other("Invalid profile data"))?;
            if user.user_id != id || user.revision < 1 {
                return Err(io::Error::other("Invalid profile identity or revision"));
            }
            current.insert(id, user);
        }
        Ok(Self {
            current,
            database: Some(database),
            ..Default::default()
        })
    }

    pub(crate) fn get<'a>(&'a self, initial: &'a User) -> &'a User {
        self.current.get(&initial.user_id).unwrap_or(initial)
    }

    // A single demo server owns this store. The caller holds its exclusive lock through commit.
    pub(crate) fn save(
        &mut self,
        input: &UpdateProfileRequest,
        mut next: User,
    ) -> Result<User, ErrorCode> {
        let id = next.user_id;
        let key = (id, input.operation_id.clone());
        let digest = digest::digest(&digest::SHA256, &input.encode_to_vec());
        next.revision = next.revision.checked_add(1).ok_or(ErrorCode::Internal)?;
        if let Some(pool) = &self.database {
            let mut conn = connection(pool)?;
            let mut tx = conn
                .start_transaction(TxOpts::default())
                .map_err(unavailable)?;
            let prior: Option<Vec<u8>> = tx.exec_first(
                "SELECT request_digest FROM ripple_profile_operations WHERE user_id=? AND operation_id=?", (id, &input.operation_id)
            ).map_err(unavailable)?;
            if let Some(saved) = prior {
                return replay(
                    &saved,
                    digest.as_ref(),
                    self.current.get(&id).ok_or(ErrorCode::Internal)?,
                );
            }
            tx.exec_drop(
                "INSERT INTO ripple_demo_profiles (user_id,profile) VALUES (?,?) AS incoming
                 ON DUPLICATE KEY UPDATE profile=incoming.profile",
                (id, next.encode_to_vec()),
            )
            .map_err(unavailable)?;
            tx.exec_drop("INSERT INTO ripple_profile_operations (user_id,operation_id,request_digest) VALUES (?,?,?)",
                (id, &input.operation_id, digest.as_ref())).map_err(unavailable)?;
            tx.commit().map_err(unavailable)?;
        } else {
            if let Some(saved) = self.operations.get(&key) {
                return replay(
                    saved,
                    digest.as_ref(),
                    self.current.get(&id).ok_or(ErrorCode::Internal)?,
                );
            }
            self.operations.insert(key, digest.as_ref().to_vec());
        }
        self.current.insert(id, next.clone());
        Ok(next)
    }
}
