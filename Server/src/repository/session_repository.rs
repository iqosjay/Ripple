use std::collections::HashMap;

use crate::session::{Identity, Session, SessionKey};
use ripple_wire::pb::{self, ErrorCode};

#[derive(Default)]
pub(crate) struct SessionRepository {
    slots: HashMap<SessionKey, Session>,
}

impl SessionRepository {
    pub(crate) fn replace(&mut self, key: SessionKey, session: Session) {
        self.slots.insert(key, session);
    }

    pub(crate) fn current(&self, identity: &Identity) -> Result<&Session, ErrorCode> {
        self.slots
            .get(&identity.key)
            .filter(|entry| entry.current.session_id == identity.session_id)
            .ok_or(ErrorCode::SessionReplaced)
    }

    pub(crate) fn remove(&mut self, identity: &Identity) -> Result<(), ErrorCode> {
        self.current(identity)?;
        self.slots.remove(&identity.key);
        Ok(())
    }

    pub(crate) fn for_device<'a>(
        &'a mut self,
        device: &'a pb::Device,
        bound: Option<SessionKey>,
    ) -> impl Iterator<Item = (SessionKey, &'a mut Session)> {
        self.slots.iter_mut().filter_map(move |(&key, session)| {
            (session.device == *device && bound.is_none_or(|existing| existing == key))
                .then_some((key, session))
        })
    }

    #[cfg(test)]
    pub(crate) fn get_mut(&mut self, key: SessionKey) -> &mut pb::Session {
        &mut self.slots.get_mut(&key).unwrap().current
    }
}
