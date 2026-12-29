use super::file_service::FileService;
use crate::{common::valid_id, repository::profile_repository, session::Identity};
use ripple_wire::rl::{ErrorCode, UpdateProfileRequest, User};

pub(super) fn valid_display_name(value: &str) -> bool {
    (1..=32).contains(&value.trim().chars().count()) && !value.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    })
}

fn validate(input: &UpdateProfileRequest) -> Result<(), ErrorCode> {
    if !valid_id(&input.operation_id)
        || (input.nickname.is_none()
            && input.avatar_file_id.is_none()
            && input.bio.is_none()
            && input.gender.is_none())
        || input
            .avatar_file_id
            .as_deref()
            .is_some_and(|id| !id.is_empty() && !valid_id(id))
        || input
            .gender
            .as_deref()
            .is_some_and(|text| !ripple_wire::profile::valid_gender(text))
        || input
            .bio
            .as_deref()
            .is_some_and(|bio| !ripple_wire::profile::valid_bio(bio))
        || input
            .nickname
            .as_ref()
            .is_some_and(|name| !valid_display_name(name))
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

pub(super) fn update(
    pool: &mysql::Pool,
    files: Option<&FileService>,
    identity: &Identity,
    input: UpdateProfileRequest,
) -> Result<User, ErrorCode> {
    validate(&input)?;
    profile_repository::save(pool, identity, &input, |tx, id| {
        files
            .ok_or(ErrorCode::UnsupportedMethod)?
            .avatar(tx, identity.key.user_id, id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_patch_is_distinct_from_clear_and_validation_precedes_replay() {
        let mut edit = UpdateProfileRequest {
            operation_id: uuid::Uuid::new_v4().as_bytes().to_vec(),
            ..Default::default()
        };
        assert_eq!(validate(&edit), Err(ErrorCode::InvalidArgument));
        edit.gender = Some(String::new());
        assert_eq!(validate(&edit), Ok(()));
        edit.gender = Some("🌊".repeat(32));
        assert_eq!(validate(&edit), Ok(()));
        edit.nickname = Some("Kai".into());
        for text in ["A\nB".into(), "🌊".repeat(33), " ".repeat(33)] {
            edit.gender = Some(text);
            assert_eq!(validate(&edit), Err(ErrorCode::InvalidArgument));
        }
        edit.gender = None;
        edit.avatar_file_id = Some(vec![1; 15]);
        assert_eq!(validate(&edit), Err(ErrorCode::InvalidArgument));
    }
}
