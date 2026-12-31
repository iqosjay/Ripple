//! Per-login durable state. The database never stores a device secret or a readable message body.
use super::{peer, DeliveryRecord};
use crate::{
    ensure,
    rl::{self, sync_event::Update, SendState},
    Result, Status,
};
use ring::{
    aead, hkdf,
    rand::{SecureRandom, SystemRandom},
};
use rl_runtime::Wire;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

pub(crate) struct Store {
    db: Connection,
    key: aead::LessSafeKey,
    pub(super) viewer: i32,
    pub(super) next_check: std::time::Instant,
    last_checked: i64,
    pub(super) more: bool,
}

pub(crate) struct Saved {
    pub(super) wire: rl::SendMessageRequest,
    pub(super) state: SendState,
    pub(super) id: i64,
    pub(super) time: i64,
    pub(super) failure: i32,
}

fn storage(_: rusqlite::Error) -> Status {
    Status::Io
}

fn seal(key: &aead::LessSafeKey, label: &[u8], mut data: Vec<u8>) -> Result<Vec<u8>> {
    let mut nonce = [0; 12];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| Status::Io)?;
    key.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(label),
        &mut data,
    )
    .map_err(|_| Status::Io)?;
    data.extend_from_slice(&nonce);
    Ok(data)
}

fn open(key: &aead::LessSafeKey, label: &[u8], data: &mut [u8]) -> Result<usize> {
    let (bytes, nonce) = data.split_at_mut(data.len().checked_sub(12).ok_or(Status::Io)?);
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| Status::Io)?;
    Ok(key
        .open_in_place(nonce, aead::Aad::from(label), bytes)
        .map_err(|_| Status::Io)?
        .len())
}

impl Store {
    pub(super) fn new(
        directory: &Path,
        endpoint: &[u8; 32],
        viewer: i32,
        session: &[u8],
        device_secret: &[u8],
    ) -> Result<Self> {
        ensure(viewer > 0 && session.len() == 16 && device_secret.len() == 32)?;
        std::fs::create_dir_all(directory).map_err(|_| Status::Io)?;
        let scope = Sha256::new()
            .chain_update(b"Ripple/delivery/v1")
            .chain_update(endpoint)
            .chain_update(viewer.to_be_bytes())
            .chain_update(session)
            .finalize();
        let file = directory.join(format!("delivery-{scope:x}.db"));
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &scope).extract(device_secret);
        let key = prk
            .expand(&[b"Ripple/device-store"], &aead::AES_256_GCM)
            .map_err(|_| Status::Io)?;
        let key = aead::LessSafeKey::new(key.into());
        let db = Connection::open(file).map_err(storage)?;
        db.busy_timeout(Duration::from_secs(3)).map_err(storage)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            PRAGMA synchronous=FULL;
            PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS progress(singleton INTEGER PRIMARY KEY CHECK(singleton=1),seq INTEGER NOT NULL);
            INSERT OR IGNORE INTO progress VALUES(1,0);
            CREATE TABLE IF NOT EXISTS changes(room INTEGER NOT NULL, mid INTEGER NOT NULL, kind INTEGER NOT NULL,
                payload BLOB NOT NULL, PRIMARY KEY(room,mid,kind)) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS removed(room INTEGER NOT NULL,mid INTEGER NOT NULL,PRIMARY KEY(room,mid)) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS outbox(
                op BLOB NOT NULL UNIQUE,room INTEGER NOT NULL,plain_box BLOB,wire_box BLOB,
                state INTEGER NOT NULL,mid INTEGER NOT NULL,created INTEGER NOT NULL,failure INTEGER NOT NULL,echoed INTEGER NOT NULL DEFAULT 0);
            CREATE INDEX IF NOT EXISTS pending ON outbox(state);
            CREATE INDEX IF NOT EXISTS echo ON outbox(room,mid);").map_err(storage)?;
        Ok(Self {
            db,
            key,
            viewer,
            next_check: std::time::Instant::now(),
            more: true,
            last_checked: 0,
        })
    }

    pub(super) fn cursor(&self) -> Result<i64> {
        self.db
            .query_row("SELECT seq FROM progress WHERE singleton=1", [], |r| {
                r.get(0)
            })
            .map_err(storage)
    }

    pub(super) fn restart(&mut self, after: i64) -> Result<()> {
        // There is no log pruning. A complete baseline can be replayed from zero.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx
            .execute("UPDATE progress SET seq=0 WHERE seq=?", [after])
            .map_err(storage)?
            == 1
        {
            tx.execute("DELETE FROM changes", []).map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn observe(db: &Connection, m: &rl::ChatMessage, k: rl::MessageKey) -> Result<()> {
        db.execute("UPDATE outbox SET state=2,mid=?1,created=?2,failure=0,wire_box=NULL,echoed=1,
              plain_box=CASE WHEN EXISTS(SELECT 1 FROM removed WHERE room=?4 AND mid=?1) THEN NULL ELSE plain_box END
              WHERE op=?3 AND room=?4 AND state IN(0,1,2) AND (mid=0 OR mid=?1) AND echoed=0",
              params![k.message_id,m.created_at,m.client_message_id,k.conversation_id]).map_err(storage)?;
        Ok(())
    }

    // History can precede the wake-up. Bind the operation to its official key
    // before handing the page to the UI, so a later tombstone wins even then.
    pub(crate) fn history(&mut self, room: i64, page: &rl::GetHistoryResponse) -> Result<()> {
        if !self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM outbox WHERE room=? AND echoed=0)",
                [room],
                |r| r.get::<_, bool>(0),
            )
            .map_err(storage)?
        {
            return Ok(());
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        for m in &page.messages {
            if m.sender_id == self.viewer && crate::valid_chat_message(m, self.viewer, room, true) {
                Self::observe(&tx, m, m.key.ok_or(Status::Protocol)?)?;
            }
        }
        tx.commit().map_err(storage)
    }

    pub(super) fn apply(&mut self, after: i64, page: &rl::GetUpdatesResponse) -> Result<bool> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        // A second connection for the same login may have committed this page already.
        if tx
            .execute(
                "UPDATE progress SET seq=? WHERE seq=?",
                params![page.through_seq, after],
            )
            .map_err(storage)?
            != 1
        {
            return Ok(false);
        }
        for item in &page.events {
            let (key, kind) = match item.update.as_ref().ok_or(Status::Protocol)? {
                Update::Message(m) => {
                    let k = m.key.ok_or(Status::Protocol)?;
                    if m.sender_id == self.viewer {
                        Self::observe(&tx, m, k)?;
                    }
                    (k, 1)
                }
                Update::Receipt(r) => (r.receipt.and_then(|r| r.key).ok_or(Status::Protocol)?, 2),
                Update::Deleted(d) => {
                    for mid in &d.message_ids {
                        let args = params![d.conversation_id, mid];
                        tx.execute("INSERT OR IGNORE INTO removed VALUES(?,?)", args)
                            .map_err(storage)?;
                        tx.execute("DELETE FROM changes WHERE room=? AND mid=?", args)
                            .map_err(storage)?;
                        tx.execute(
                            "UPDATE outbox SET plain_box=NULL,wire_box=NULL WHERE room=? AND mid=?",
                            args,
                        )
                        .map_err(storage)?;
                    }
                    continue;
                }
                Update::Suppressed(_) => continue,
                _ => return Err(Status::Protocol),
            };
            let raw = item.encode_to_vec().map_err(|_| Status::Protocol)?;
            let payload = seal(&self.key, b"event", raw)?;
            tx.execute(
                "INSERT OR REPLACE INTO changes(room,mid,kind,payload) SELECT ?1,?2,?3,?4
                 WHERE NOT EXISTS(SELECT 1 FROM removed WHERE room=?1 AND mid=?2)",
                params![key.conversation_id, key.message_id, kind, payload],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(true)
    }

    fn body(&self, op: &[u8], data: Vec<u8>) -> Result<rl::MessageBody> {
        let mut bytes = Zeroizing::new(data);
        let len = open(&self.key, op, &mut bytes)?;
        rl::MessageBody::decode(&bytes[..len]).map_err(|_| Status::Io)
    }

    pub(crate) fn retry(&self, request: &rl::SendMessageRequest) -> Result<Option<Saved>> {
        let Some((room, body)) = self
            .db
            .query_row(
                "SELECT room,plain_box FROM outbox WHERE op=?",
                [&request.client_message_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<Vec<u8>>>(1)?)),
            )
            .optional()
            .map_err(storage)?
        else {
            return Ok(None);
        };
        ensure(room == request.conversation_id)?;
        let original = self.body(&request.client_message_id, body.ok_or(Status::Invalid)?)?;
        ensure(Some(&original) == request.body.as_ref())?;
        Ok(Some(self.saved(&request.client_message_id)?))
    }

    pub(crate) fn enqueue(
        &mut self,
        request: &rl::SendMessageRequest,
        wire: &rl::SendMessageRequest,
    ) -> Result<Saved> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Status::Io)?
            .as_millis() as i64;
        let op = &wire.client_message_id;
        let body = request
            .body
            .as_ref()
            .ok_or(Status::Invalid)?
            .encode_to_vec()
            .map_err(|_| Status::Invalid)?;
        let body = seal(&self.key, op, body)?;
        let payload = seal(
            &self.key,
            op,
            wire.encode_to_vec().map_err(|_| Status::Invalid)?,
        )?;
        self.db
            .execute(
                "INSERT INTO outbox(op,room,plain_box,wire_box,state,mid,created,failure)
            VALUES(?,?,?,?,0,0,?,0) ON CONFLICT(op) DO NOTHING",
                params![op, wire.conversation_id, body, payload, now],
            )
            .map_err(storage)?;
        self.retry(request)?.ok_or(Status::Io)
    }
    pub(super) fn saved(&self, op: &[u8]) -> Result<Saved> {
        let (room, payload, state, id, time, failure): (i64, Option<Vec<u8>>, i32, i64, i64, i32) =
            self.db
                .query_row(
                    "SELECT room,wire_box,state,mid,created,failure FROM outbox WHERE op=?",
                    [op],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .map_err(storage)?;
        let state = SendState::try_from(state).map_err(|_| Status::Io)?;
        let wire = if let Some(mut bytes) = payload {
            let n = open(&self.key, op, &mut bytes)?;
            let request = rl::SendMessageRequest::decode(&bytes[..n]).map_err(|_| Status::Io)?;
            ensure(
                request.conversation_id == room
                    && request.client_message_id == op
                    && request.allow_pending,
            )?;
            request
        } else {
            ensure(matches!(state, SendState::Sent | SendState::Failed))?;
            rl::SendMessageRequest {
                conversation_id: room,
                client_message_id: op.to_vec(),
                ..Default::default()
            }
        };
        Ok(Saved {
            wire,
            state,
            id,
            time,
            failure,
        })
    }

    pub(super) fn waiting(&self) -> Result<bool> {
        self.db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM outbox WHERE state IN (0,1))",
                [],
                |r| r.get(0),
            )
            .map_err(storage)
    }

    pub(super) fn pending(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT rowid,op FROM outbox WHERE state IN (0,1)
            ORDER BY rowid<=?,rowid LIMIT 16",
            )
            .map_err(storage)?;
        let mut rows = stmt.query([self.last_checked]).map_err(storage)?;
        let mut ops = Vec::new();
        while let Some(row) = rows.next().map_err(storage)? {
            self.last_checked = row.get(0).map_err(storage)?;
            ops.push(row.get(1).map_err(storage)?);
        }
        Ok(ops)
    }

    pub(super) fn record(&self, result: &rl::SendMessageResponse) -> Result<bool> {
        let mid = result.key.map_or(0, |k| k.message_id);
        let changed=self.db.execute("UPDATE outbox SET state=?1,mid=?2,failure=?3,
            created=CASE WHEN ?1=2 THEN ?4 ELSE created END,
            wire_box=CASE WHEN ?1 IN(2,3) THEN NULL ELSE wire_box END,
            plain_box=CASE WHEN EXISTS(SELECT 1 FROM removed d WHERE d.room=outbox.room AND d.mid=?2) THEN NULL ELSE plain_box END
            WHERE op=?5 AND state IN(0,1) AND state<>?1",
            params![result.state,mid,result.failure,result.created_at,result.client_message_id]).map_err(storage)?;
        Ok(changed == 1)
    }

    pub(super) fn rooms(&self) -> Result<Vec<i32>> {
        self.db
            .prepare("SELECT room FROM removed UNION SELECT room FROM outbox")
            .map_err(storage)?
            .query_map([], |r| r.get::<_, i64>(0))
            .map_err(storage)?
            .map(|r| peer(self.viewer, r.map_err(storage)?))
            .collect()
    }

    pub(super) fn deleted(&self, room: i64) -> Result<Vec<i64>> {
        self.db
            .prepare("SELECT mid FROM removed WHERE room=? ORDER BY mid")
            .map_err(storage)?
            .query_map([room], |r| r.get(0))
            .map_err(storage)?
            .collect::<rusqlite::Result<_>>()
            .map_err(storage)
    }

    pub(super) fn records(&self, room: i64) -> Result<Vec<DeliveryRecord>> {
        let mut stmt=self.db.prepare("SELECT op,plain_box,state,mid,created,failure FROM outbox WHERE room=? ORDER BY rowid").map_err(storage)?;
        let mut rows = stmt.query([room]).map_err(storage)?;
        let mut records = Vec::new();
        while let Some(r) = rows.next().map_err(storage)? {
            let operation: Vec<u8> = r.get(0).map_err(storage)?;
            let plain: Option<Vec<u8>> = r.get(1).map_err(storage)?;
            let deleted = plain.is_none();
            let body = plain
                .map(|b| self.body(&operation, b))
                .transpose()?
                .unwrap_or_default();
            records.push(DeliveryRecord {
                operation,
                body,
                deleted,
                state: SendState::try_from(r.get::<_, i32>(2).map_err(storage)?)
                    .map_err(|_| Status::Io)?,
                message_id: r.get(3).map_err(storage)?,
                created_at: r.get(4).map_err(storage)?,
                failure: r.get(5).map_err(storage)?,
            });
        }
        Ok(records)
    }

    pub(super) fn acknowledge(&self, op: &[u8]) -> Result<()> {
        self.db
            .execute("DELETE FROM outbox WHERE op=? AND (state=3 OR (state=2 AND (echoed=1 OR plain_box IS NULL)))", [op])
            .map_err(storage)?;
        Ok(())
    }
}
