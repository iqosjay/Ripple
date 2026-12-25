//! Passwords cross the authenticated TLS stream once. Only salted PHC records reach MySQL.
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2, Params,
};
use ripple_wire::pb::ErrorCode;
use tokio::sync::Semaphore;

// Reserve headroom for session recovery and mail on the shared host.
static WORKERS: Semaphore = Semaphore::const_new(2);

pub(super) fn valid(value: &[u8]) -> bool {
    if value.len() > 512 {
        return false;
    }
    std::str::from_utf8(value).is_ok_and(|text| {
        (15..=128).contains(&text.chars().count())
            && !text.trim().is_empty()
            && !text.chars().any(char::is_control)
    })
}

fn engine() -> Argon2<'static> {
    Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        Params::new(19 * 1024, 2, 1, None).expect("fixed Argon2 parameters"),
    )
}

pub(super) fn hash(value: &[u8]) -> Result<String, ErrorCode> {
    let _permit = WORKERS.try_acquire().map_err(|_| ErrorCode::Unavailable)?;
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|_| ErrorCode::Internal)?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| ErrorCode::Internal)?;
    engine()
        .hash_password(value, &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| ErrorCode::Internal)
}

pub(super) fn matches(value: &[u8], record: &str) -> Result<bool, ErrorCode> {
    let _permit = WORKERS.try_acquire().map_err(|_| ErrorCode::Unavailable)?;
    let stored = PasswordHash::new(record).map_err(|_| ErrorCode::Internal)?;
    match engine().verify_password(value, &stored) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(_) => Err(ErrorCode::Internal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_unicode_passphrases_without_silently_trimming_them() {
        assert!(!valid(&[b'a'; 14]));
        assert!(!valid(&[b' '; 20]));
        assert!(!valid(&[0xff; 20]));
        assert!(!valid(&[b'a'; 129]));
        assert!(!valid(b"do not allow\ncontrol characters"));
        assert!(valid("🌊".repeat(128).as_bytes()));
        let phrase = b" leading and trailing spaces ";
        assert!(valid(phrase));
        let stored = hash(phrase).unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert_ne!(stored, hash(phrase).unwrap());
        assert!(matches(phrase, &stored).unwrap());
        assert!(!matches(phrase.trim_ascii(), &stored).unwrap());
    }
}
