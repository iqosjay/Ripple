//! Public fixtures for the opt-in, in-memory demo. These identities have no credentials.

#[derive(Clone, Copy)]
pub struct User {
    pub id: i32,
    pub name: &'static str,
    pub email: &'static str,
}

pub const USERS: [User; 2] = [
    User {
        id: 1001,
        name: "Alice",
        email: "alice@example.test",
    },
    User {
        id: 1002,
        name: "Bob",
        email: "bob@example.test",
    },
];

pub const CHAT_ID: i64 = ((USERS[1].id as i64) << 32) | USERS[0].id as i64;
pub const MAX_TEXT_BYTES: usize = 4096;
