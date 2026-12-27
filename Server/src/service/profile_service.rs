use super::file_service::FileService;
use crate::{
    common::valid_id,
    repository::profile_repository::{self, Change},
};
use ripple_wire::pb::{ErrorCode, UpdateProfileRequest};

pub(super) fn valid_display_name(value: &str) -> bool {
    (1..=32).contains(&value.trim().chars().count()) && !value.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    })
}

pub(super) fn update(
    pool: &mysql::Pool,
    files: Option<&FileService>,
    uid: i32,
    input: UpdateProfileRequest,
) -> Result<Change, ErrorCode> {
    if !valid_id(&input.operation_id)
        || (input.nickname.is_none() && input.avatar_file_id.is_none() && input.bio.is_none())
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
    let image = match input.avatar_file_id.as_deref() {
        None | Some([]) => None,
        Some(id) if valid_id(id) => {
            Some(files.ok_or(ErrorCode::UnsupportedMethod)?.avatar(uid, id)?)
        }
        _ => return Err(ErrorCode::InvalidArgument),
    };
    profile_repository::save(pool, uid, &input, image)
}
