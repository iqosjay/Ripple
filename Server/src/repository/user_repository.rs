use std::{collections::HashMap, io};

use ripple_wire::pb::{Account, ErrorCode};

pub(crate) struct UserRepository {
    users: HashMap<i32, Account>,
    by_email: HashMap<String, i32>,
}

impl UserRepository {
    pub(crate) fn new<const N: usize>(entries: [Account; N]) -> io::Result<(Self, [i32; N])> {
        let mut users = HashMap::with_capacity(N);
        let mut by_email = HashMap::with_capacity(N);
        let mut ids = [0; N];
        for (id, account) in ids.iter_mut().zip(entries) {
            *id = account
                .profile
                .as_ref()
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "Missing account profile")
                })?
                .user_id;
            if *id <= 0 || users.contains_key(id) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid or duplicate user ID",
                ));
            }
            if account.email.is_empty()
                || by_email
                    .insert(account.email.to_ascii_lowercase(), *id)
                    .is_some()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid or duplicate account email",
                ));
            }
            users.insert(*id, account);
        }
        Ok((Self { users, by_email }, ids))
    }

    pub(crate) fn find(&self, email: &str) -> Result<i32, ErrorCode> {
        self.by_email
            .get(&email.to_ascii_lowercase())
            .copied()
            .ok_or(ErrorCode::InvalidArgument)
    }

    pub(crate) fn get(&self, id: i32) -> Result<&Account, ErrorCode> {
        self.users.get(&id).ok_or(ErrorCode::Unauthenticated)
    }
}
