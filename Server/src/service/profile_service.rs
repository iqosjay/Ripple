//! Public demo profiles are independent of the two fixed sign-in identities.
use ripple_wire::pb::{
    self, download_chunk_request::Source, response::Payload as Response, ErrorCode,
};

use super::Backend;
use crate::common::valid_id;

pub(super) fn valid_display_name(value: &str) -> bool {
    (1..=32).contains(&value.trim().chars().count()) && !value.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    })
}

impl Backend {
    fn initial(&self, id: i32) -> Result<&pb::User, ErrorCode> {
        if !self.chat.members.contains(&id) {
            return Err(ErrorCode::NotFound);
        }
        self.auth
            .users
            .get(id)?
            .profile
            .as_ref()
            .ok_or(ErrorCode::Internal)
    }

    pub(super) fn profile(&self, user_id: i32) -> Result<pb::User, ErrorCode> {
        let initial = self.initial(user_id)?;
        Ok(self
            .profiles
            .read()
            .map_err(|_| ErrorCode::Internal)?
            .get(initial)
            .clone())
    }

    pub(super) fn update_profile(
        &self,
        user_id: i32,
        input: pb::UpdateProfileRequest,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&input.operation_id)
            || (input.nickname.is_none() && input.avatar_file_id.is_none())
        {
            return Err(ErrorCode::InvalidArgument);
        }
        let initial = self.initial(user_id)?;
        let mut profiles = self.profiles.write().map_err(|_| ErrorCode::Internal)?;
        let mut next = profiles.get(initial).clone();
        if let Some(value) = &input.nickname {
            let name = value.trim();
            if !valid_display_name(value) {
                return Err(ErrorCode::InvalidArgument);
            }
            next.nickname = name.into();
        }
        if let Some(id) = &input.avatar_file_id {
            next.avatar = if id.is_empty() {
                None
            } else {
                if !valid_id(id) {
                    return Err(ErrorCode::InvalidArgument);
                }
                Some(self.files.avatar(user_id, id)?)
            };
            next.avatar_file_id.clone_from(id);
        }
        let profile = profiles.save(&input, next)?;
        Ok(Response::UpdateProfile(pb::UpdateProfileResponse {
            profile: Some(profile),
        }))
    }

    pub(super) fn download_avatar(
        &self,
        input: pb::DownloadChunkRequest,
    ) -> Result<Response, ErrorCode> {
        let Some(Source::UserId(user_id)) = input.source else {
            return Err(ErrorCode::PermissionDenied);
        };
        // A replacement cannot take effect between the visibility check and the chunk read.
        let profiles = self.profiles.read().map_err(|_| ErrorCode::Internal)?;
        let profile = profiles.get(self.initial(user_id)?);
        if input.file_id.is_empty() || input.file_id != profile.avatar_file_id {
            return Err(ErrorCode::PermissionDenied);
        }
        self.files
            .download_avatar(input)
            .map(Response::DownloadChunk)
    }
}
