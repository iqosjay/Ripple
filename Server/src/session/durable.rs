//! A device-bound session is replaced or rotated in one MySQL transaction.
use std::io;

use mysql::{prelude::Queryable, Pool, TxOpts};
use prost::Message;
use ripple_wire::pb::{self, request::Payload as Request, ErrorCode};
use subtle::ConstantTimeEq;

use super::{protection::Protection, Identity, Session, SessionKey};
use crate::{
    common::{clock::unix_millis, valid_id},
    repository::database::{connection, unavailable},
};

#[derive(Message)]
struct Record {
    #[prost(message, required, tag = "1")]
    current: pb::Session,
    #[prost(message, optional, tag = "2")]
    previous: Option<pb::RefreshSessionRequest>,
}

pub(crate) struct DurableSessions {
    pub(crate) pool: Pool,
    pub(crate) keys: Protection,
    demo: bool,
}

impl Session {
    pub(crate) fn identity(&self) -> Result<Identity, ErrorCode> {
        let account = self.current.account.as_ref().ok_or(ErrorCode::Internal)?;
        Ok(Identity {
            key: SessionKey {
                user_id: account.profile.as_ref().ok_or(ErrorCode::Internal)?.user_id,
                platform: self.device.platform,
            },
            session_id: self.current.session_id.clone(),
        })
    }
}

impl DurableSessions {
    pub(crate) fn open(pool: Pool, demo: bool) -> io::Result<Self> {
        let keys = Protection::load()?;
        let store = Self { pool, keys, demo };
        store
            .check()
            .map_err(|_| io::Error::other("Check the application key and MySQL auth migration"))?;
        Ok(store)
    }

    fn check(&self) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        let verifier = self.keys.tag(b"key-check-v1", &[]);
        conn.exec_drop(
            "INSERT INTO ripple_auth_keys (slot, verifier) VALUES (1, ?)
             ON DUPLICATE KEY UPDATE slot = slot",
            (&verifier,),
        )
        .map_err(unavailable)?;
        let saved: Vec<u8> = conn
            .query_first("SELECT verifier FROM ripple_auth_keys WHERE slot = 1")
            .map_err(unavailable)?
            .ok_or(ErrorCode::Internal)?;
        if !bool::from(verifier.ct_eq(&saved)) {
            return Err(ErrorCode::Internal);
        }
        conn.query_drop(
            "SELECT access_tag, refresh_tag, previous_tag, sealed FROM ripple_sessions LIMIT 0",
        )
        .map_err(unavailable)
    }

    fn token(&self, purpose: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
        (!bytes.is_empty()).then(|| self.keys.tag(purpose, &[bytes]))
    }

    fn context(&self, device: &pb::Device, id: &[u8]) -> Vec<u8> {
        self.keys.tag(
            b"session-v1",
            &[
                id,
                &device.device_id,
                &device.platform.to_be_bytes(),
                &[self.demo as u8],
            ],
        )
    }

    pub(crate) fn replace(
        &self,
        tx: &mut impl Queryable,
        session: &Session,
    ) -> Result<(), ErrorCode> {
        let identity = session.identity()?;
        let current = &session.current;
        let record = Record {
            current: current.clone(),
            previous: session.previous_refresh.clone(),
        };
        let context = self.context(&session.device, &identity.session_id);
        let sealed = self.keys.seal(&context, &record.encode_to_vec())?;
        let access = self.token(b"access", &current.access_token);
        let refresh = self.token(b"refresh", &current.refresh_token);
        let previous = session
            .previous_refresh
            .as_ref()
            .and_then(|r| self.token(b"refresh", &r.refresh_token));
        tx.exec_drop(
            "DELETE FROM ripple_sessions WHERE user_id = ? AND platform = ?",
            (identity.key.user_id, identity.key.platform),
        )
        .map_err(unavailable)?;
        tx.exec_drop(
            "INSERT INTO ripple_sessions
             (user_id, platform, session_id, device_id, access_tag, refresh_tag, previous_tag, expires_ms, sealed)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (identity.key.user_id, identity.key.platform, &identity.session_id, &session.device.device_id,
             access, refresh, previous, current.access_expires_at, sealed),
        ).map_err(unavailable)
    }

    pub(crate) fn save(&self, session: &Session) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        self.replace(&mut tx, session)?;
        tx.commit().map_err(unavailable)
    }

    pub(crate) fn load(
        &self,
        tx: &mut impl Queryable,
        device: &pb::Device,
        id: &[u8],
    ) -> Result<Session, ErrorCode> {
        let (user_id, bytes): (i32, Vec<u8>) = tx
            .exec_first(
                "SELECT user_id, sealed FROM ripple_sessions
             WHERE session_id = ? AND platform = ? AND device_id = ? FOR UPDATE",
                (id, device.platform, &device.device_id),
            )
            .map_err(unavailable)?
            .ok_or(ErrorCode::SessionReplaced)?;
        if (user_id < 10000) != self.demo {
            return Err(ErrorCode::Unauthenticated);
        }
        let payload = self.keys.open(&self.context(device, id), bytes)?;
        let record = Record::decode(payload.as_slice()).map_err(|_| ErrorCode::Internal)?;
        let session = Session {
            device: device.clone(),
            current: record.current,
            previous_refresh: record.previous,
        };
        if session.current.session_id != id || session.identity()?.key.user_id != user_id {
            return Err(ErrorCode::Internal);
        }
        Ok(session)
    }

    pub(crate) fn recover(
        &self,
        device: &pb::Device,
        bound: Option<&Identity>,
        request: &Request,
    ) -> Result<Session, ErrorCode> {
        if self.demo && device.platform() != pb::Platform::Android {
            return Err(ErrorCode::UnsupportedMethod);
        }
        let mut conn = connection(&self.pool)?;
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .map_err(unavailable)?;
        let id: Option<Vec<u8>> = match request {
            Request::ResumeSession(r) if r.access_token.len() == 32 => tx.exec_first(
                "SELECT session_id FROM ripple_sessions WHERE access_tag = ? AND device_id = ? FOR UPDATE",
                (self.token(b"access", &r.access_token), &device.device_id),
            ),
            Request::RefreshSession(r) if !valid_id(&r.operation_id) => return Err(ErrorCode::InvalidArgument),
            Request::RefreshSession(r) if r.refresh_token.len() == 32 => {
                let tag = self.token(b"refresh", &r.refresh_token);
                tx.exec_first(
                    "SELECT session_id FROM ripple_sessions WHERE (refresh_tag = ? OR previous_tag = ?)
                     AND device_id = ? FOR UPDATE",
                    (&tag, &tag, &device.device_id),
                )
            }
            _ => return Err(ErrorCode::Unauthenticated),
        }.map_err(unavailable)?;
        let id = id.ok_or(ErrorCode::Unauthenticated)?;
        if bound.is_some_and(|identity| identity.session_id != id) {
            return Err(ErrorCode::SessionReplaced);
        }
        let mut session = self.load(&mut tx, device, &id)?;
        match request {
            Request::ResumeSession(r) if session.accepts(&r.access_token) => {}
            Request::RefreshSession(r) => {
                session.refresh(r)?;
                self.replace(&mut tx, &session)?;
            }
            _ => return Err(ErrorCode::Unauthenticated),
        }
        tx.commit().map_err(unavailable)?;
        Ok(session)
    }

    pub(crate) fn logout(&self, identity: &Identity) -> Result<(), ErrorCode> {
        let mut conn = connection(&self.pool)?;
        conn.exec_drop(
            "DELETE FROM ripple_sessions WHERE user_id = ? AND platform = ? AND session_id = ?",
            (
                identity.key.user_id,
                identity.key.platform,
                &identity.session_id,
            ),
        )
        .map_err(unavailable)?;
        if conn.affected_rows() == 0 {
            return Err(ErrorCode::SessionReplaced);
        }
        Ok(())
    }

    pub(crate) fn authorize(&self, identity: &Identity) -> Result<(), ErrorCode> {
        let expires: i64 = connection(&self.pool)?.exec_first(
            "SELECT expires_ms FROM ripple_sessions WHERE user_id = ? AND platform = ? AND session_id = ?",
            (identity.key.user_id, identity.key.platform, &identity.session_id),
        ).map_err(unavailable)?.ok_or(ErrorCode::SessionReplaced)?;
        if (!self.demo || identity.key.platform == pb::Platform::Android as i32) && expires <= unix_millis() {
            return Err(ErrorCode::Unauthenticated);
        }
        Ok(())
    }
}
