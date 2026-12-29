//! The worker serializes edits with authentication changes and profile invalidations.
use super::*;

rl_runtime::record! {
    #[derive(Default, PartialEq, Eq)]
    struct PendingEdit {
        service: Vec<u8>,
        owner: i32,
        device: Vec<u8>,
        operation: Vec<u8>,
        nickname: Option<String>,
        photo: Option<Vec<u8>>,
        bio: Option<String>,
        gender: Option<String>,
    }
}

impl PendingEdit {
    fn matches(&self, service: &[u8], owner: i32, device: &[u8]) -> bool {
        self.owner > 0 && self.owner == owner && self.service == service && self.device == device
    }
}

fn retryable(status: Status) -> bool {
    matches!(
        status,
        Status::Io
            | Status::Timeout
            | Status::Tls
            | Status::Protocol
            | Status::Rejected
            | Status::RateLimited
            | Status::Unavailable
    )
}

impl Worker {
    pub(super) fn save_edit(&self, edit: &ProfileEdit) -> Result<(), &'static str> {
        if edit.owner <= 0 || edit.owner != self.db.id.uid {
            return Err("账号已切换，请重新打开个人资料。");
        }
        if self
            .db
            .get::<PendingEdit>("profile_edit")
            .map_err(|_| "无法读取待保存的资料。")?
            .is_some()
        {
            return Err("上次资料修改仍在等待确认，请稍后再试。");
        }
        // A retry must never reopen a path whose contents may have changed.
        let photo = edit
            .photo
            .as_ref()
            .map(|path| media::avatar(path).ok_or("无法读取头像。"))
            .transpose()?;
        let pending = PendingEdit {
            service: self.db.service.clone(),
            owner: edit.owner,
            device: self.db.id.device.clone(),
            operation: operation(),
            nickname: edit.nickname.clone(),
            photo,
            bio: edit.bio.clone(),
            gender: edit.gender.clone(),
        };
        self.db
            .put("profile_edit", &pending)
            .map_err(|_| "无法保存本机资料修改。")
    }

    pub(super) fn submit_edit(&mut self, c: &mut Client) -> Rpc {
        let Some(edit) = self
            .db
            .get::<PendingEdit>("profile_edit")
            .map_err(|_| Status::Unavailable)?
        else {
            return Ok(());
        };
        if c.user_id() != self.db.id.uid {
            return Err(Status::Rejected);
        }
        if !edit.matches(&self.db.service, c.user_id(), &self.db.id.device) {
            self.db
                .clear_profile_edit()
                .map_err(|_| Status::Unavailable)?;
            return Ok(());
        }
        let result = c.update_profile(
            &edit.operation,
            edit.nickname.as_deref().map(str::trim),
            edit.photo.as_deref(),
            edit.bio.as_deref(),
            edit.gender.as_deref(),
        );
        if let Err(status) = &result {
            if retryable(*status) {
                return Err(*status);
            }
        }
        self.db
            .clear_profile_edit()
            .map_err(|_| Status::Unavailable)?;
        match result {
            Ok(user) => {
                self.home.set_profile(user);
                self.publish();
                self.notify.send(Event::ProfileSaved(ProfileEdit {
                    owner: edit.owner,
                    nickname: edit.nickname,
                    photo: None,
                    bio: edit.bio,
                    gender: edit.gender,
                }));
            }
            Err(status) => self.notify.send(Event::Info(message(status))),
        }
        Ok(())
    }

    pub(super) fn invalidate_profiles(&mut self) {
        self.home.contacts.clear();
        self.avatars.clear();
        self.jobs.clear();
        self.notify.send(Event::ProfilesInvalidated);
        if self.db.clear_avatars().is_err() {
            self.notify.send(Event::Info("本机头像缓存清理失败。"));
        }
        self.publish();
    }

    // Discard an in-flight read if its permissions changed before the reply arrived.
    pub(super) fn profile_changes(&mut self, c: &mut Client) -> bool {
        let changes = c.take_profile_changes();
        if changes.is_empty() || self.db.id.uid <= 0 {
            return false;
        }
        if changes.access_changed {
            self.invalidate_profiles();
            self.profiles_dirty = true;
            return true;
        }
        if changes
            .revisions
            .iter()
            .any(|(&id, &revision)| self.home.user(id).is_none_or(|u| u.revision < revision))
        {
            self.profiles_dirty = true;
            self.notify.send(Event::ProfilesChanged(changes.revisions));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_runtime::Wire;

    #[test]
    fn persisted_edit_replays_only_for_the_same_service_account_and_login() {
        let edit = PendingEdit {
            service: vec![1],
            owner: 10001,
            device: vec![2],
            operation: operation(),
            photo: Some(vec![3, 4]),
            gender: Some("  自定义  ".into()),
            bio: Some(String::new()),
            ..Default::default()
        };
        let copy = PendingEdit::decode(&edit.encode_to_vec().unwrap()).unwrap();
        assert!(copy == edit);
        assert!(copy.matches(&[1], 10001, &[2]));
        assert!(!copy.matches(&[9], 10001, &[2]));
        assert!(!copy.matches(&[1], 10002, &[2]));
        assert!(!copy.matches(&[1], 10001, &[9]));
        assert!(retryable(Status::Timeout));
        assert!(retryable(Status::Rejected));
        assert!(!retryable(Status::Invalid));
        assert!(!retryable(Status::PermissionDenied));
    }
}
