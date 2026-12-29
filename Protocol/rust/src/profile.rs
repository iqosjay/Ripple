//! Rules shared by profile writers and readers.
use crate::rl::find_user_request::Query;

pub const BIO_LIMIT: usize = 140;
pub const GENDER_LIMIT: usize = 32;

pub fn valid_password(value: &str) -> bool {
    value.len() <= 512
        && (15..=128).contains(&value.chars().count())
        && !value.trim().is_empty()
        && !value.chars().any(char::is_control)
}

pub fn valid_bio(value: &str) -> bool {
    valid_line(value, BIO_LIMIT)
}

pub fn valid_gender(value: &str) -> bool {
    valid_line(value, GENDER_LIMIT)
}

fn valid_line(value: &str, limit: usize) -> bool {
    value.chars().count() <= limit && !value.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    })
}

pub fn valid_email(email: &str) -> bool {
    let Some((name, host)) = email.split_once('@') else {
        return false;
    };
    let basic = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    email.len() <= 254
        && (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name.bytes().all(|b| basic(b) || b"._%+-".contains(&b))
        && host.contains('.')
        && host.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| basic(b) || b == b'-')
        })
}

pub fn normalized_email(input: &str) -> Option<String> {
    let address = input.trim().to_ascii_lowercase();
    valid_email(&address).then_some(address)
}

pub fn lookup(input: &str) -> Option<Query> {
    let value = input.trim();
    if value.bytes().all(|v| v.is_ascii_digit()) {
        value
            .parse::<i32>()
            .ok()
            .filter(|id| *id == 1 || *id >= 10000)
            .map(Query::UserId)
    } else {
        normalized_email(value).map(Query::Email)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_line_bio_can_be_cleared() {
        assert!(valid_bio(""));
        assert!(valid_bio(&"🌊".repeat(140)));
        assert!(!valid_bio(&"🌊".repeat(141)));
        for bad in ["\n", "abc\r", "a\0b", "\u{2028}", "\u{202e}", "\u{2066}"] {
            assert!(!valid_bio(bad));
        }
    }

    #[test]
    fn gender_counts_scalars_before_trimming() {
        assert!(valid_gender(""));
        assert!(valid_gender(&"\u{1f30a}".repeat(32)));
        assert!(!valid_gender(&format!(" {}", "x".repeat(32))));
        for c in [
            '\n', '\r', '\0', '\u{85}', '\u{61c}', '\u{200f}', '\u{2028}', '\u{206f}',
        ] {
            assert!(!valid_gender(&format!("x{c}")));
        }
    }

    #[test]
    fn lookup_requires_a_full_key() {
        assert_eq!(lookup(" 10001 "), Some(Query::UserId(10001)));
        assert_eq!(lookup("1"), Some(Query::UserId(1)));
        assert_eq!(
            lookup(" Alice+Tag@Example.TEST "),
            Some(Query::Email("alice+tag@example.test".into()))
        );
        for bad in [
            "",
            "0",
            "+10001",
            "2147483648",
            "abc",
            "e@site",
            "@example.test",
            "a..b@example.test",
        ] {
            assert_eq!(lookup(bad), None);
        }
    }
}
