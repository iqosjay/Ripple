//! Explicit two-device approval. The local confirmation never survives a reconnect.
use super::*;
use std::fmt::Write;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityCenter {
    pub platform: i32,
    pub devices: Vec<SecurityDevice>,
    pub tickets: Vec<HistoryTicket>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityDevice {
    pub platform: i32,
    pub id: String,
    pub login_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryTicket {
    pub id: String,
    pub source: i32,
    pub target: i32,
    pub created_ms: i64,
    pub expires_ms: i64,
    pub state: i32,
    pub count: i64,
    pub code: String,
    pub raw: rl::HistoryTicket,
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(&mut out, "{b:02X}").unwrap();
    }
    out
}

fn code(user: i32, t: &rl::HistoryTicket) -> String {
    let digest = Sha256::new()
        .chain_update(b"Ripple/history/verify-v1")
        .chain_update(user.to_be_bytes())
        .chain_update(&t.ticket)
        .chain_update(&t.source_key)
        .chain_update(&t.target_key)
        .finalize();
    format!(
        "{} {} {}",
        hex(&digest[..2]),
        hex(&digest[2..4]),
        hex(&digest[4..6])
    )
}

#[cfg(test)]
#[test]
fn approval_code_has_the_same_grouping_and_byte_order_as_web() {
    let mut ticket = vec![0u8; 16];
    ticket[6] = 0x40;
    ticket[8] = 0x80;
    let item = rl::HistoryTicket {
        ticket,
        source_key: vec![1; 32],
        target_key: vec![2; 32],
        ..Default::default()
    };
    assert_eq!(code(42, &item), "1334 F331 1A96");
    assert_ne!(code(43, &item), code(42, &item));
}

impl HistoryTicket {
    fn same(&self, other: &Self) -> bool {
        self.raw.ticket == other.raw.ticket
            && self.raw.source_key == other.raw.source_key
            && self.raw.target_key == other.raw.target_key
            && self.source == other.source
            && self.target == other.target
            && self.code == other.code
    }
}

impl Client {
    pub fn security_center(&mut self) -> Result<SecurityCenter> {
        self.runtime.block_on(self.inner.security_center())
    }
    pub fn request_history(&mut self, source: i32) -> Result<SecurityCenter> {
        self.runtime.block_on(self.inner.request_history(source))
    }
    pub fn review_history(
        &mut self,
        ticket: &HistoryTicket,
        approve: bool,
    ) -> Result<SecurityCenter> {
        self.runtime
            .block_on(self.inner.review_history(ticket, approve))
    }
    pub fn continue_history(&mut self, ticket: &HistoryTicket) -> Result<SecurityCenter> {
        self.runtime.block_on(self.inner.continue_history(ticket))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    fn center(&self, input: Option<rl::SecurityCenter>) -> Result<SecurityCenter> {
        let input = input.ok_or(Status::Protocol)?;
        ensure(
            self.id > 1
                && input.devices.len() <= ripple_wire::MAX_ACTIVE_SESSIONS
                && input.tickets.len() <= 48,
        )?;
        let mut center = SecurityCenter::default();
        for d in input.devices {
            let id = hex(&d.public_key);
            ensure(
                rl::Platform::try_from(d.platform).is_ok_and(|p| p.supports_hello())
                    && d.public_key.len() == 32
                    && d.login_ms > 0
                    && !center
                        .devices
                        .iter()
                        .any(|old| old.platform == d.platform || old.id == id),
            )?;
            if d.public_key == self.private.public {
                center.platform = d.platform;
            }
            center.devices.push(SecurityDevice {
                platform: d.platform,
                id,
                login_ms: d.login_ms,
            });
        }
        ensure(center.platform > 0)?;
        for t in input.tickets {
            ensure(
                crate::valid_uuid(&t.ticket)
                    && t.source != t.target
                    && t.source_key != t.target_key
                    && t.source_key.len() == 32
                    && t.target_key.len() == 32
                    && (1..=5).contains(&t.state)
                    && t.count >= 0
                    && ((t.source == center.platform && t.source_key == self.private.public)
                        || (t.target == center.platform && t.target_key == self.private.public)),
            )?;
            if t.state <= 2 {
                for (p, k) in [(t.source, &t.source_key), (t.target, &t.target_key)] {
                    ensure(
                        center
                            .devices
                            .iter()
                            .any(|d| d.platform == p && d.id == hex(k)),
                    )?;
                }
            }
            center.tickets.push(HistoryTicket {
                id: hex(&t.ticket),
                source: t.source,
                target: t.target,
                created_ms: t.created_ms,
                expires_ms: t.expires_ms,
                state: t.state,
                count: t.count,
                code: code(self.id, &t),
                raw: t,
            });
        }
        Ok(center)
    }

    pub async fn security_center(&mut self) -> Result<SecurityCenter> {
        let response = self
            .invoke::<rl::rpc::SecurityCenter>(rl::SecurityCenterRequest {})
            .await?;
        self.center(response.center)
    }

    pub async fn request_history(&mut self, source: i32) -> Result<SecurityCenter> {
        let list = self
            .invoke::<rl::rpc::SecurityCenter>(rl::SecurityCenterRequest {})
            .await?;
        let device = list
            .center
            .and_then(|c| c.devices.into_iter().find(|d| d.platform == source))
            .ok_or(Status::NotFound)?;
        ensure(device.public_key != self.private.public && device.public_key.len() == 32)?;
        let ticket = crate::operation();
        let response = self
            .invoke::<rl::rpc::RequestHistory>(rl::RequestHistoryRequest {
                source_key: device.public_key.clone(),
                ticket: ticket.clone(),
            })
            .await?;
        let center = self.center(response.center)?;
        ensure(center.tickets.iter().any(|t| {
            t.raw.ticket == ticket
                && t.raw.source_key == device.public_key
                && t.target == center.platform
        }))?;
        Ok(center)
    }

    pub async fn review_history(
        &mut self,
        ticket: &HistoryTicket,
        approve: bool,
    ) -> Result<SecurityCenter> {
        if approve {
            ensure(
                self.private.public == ticket.raw.source_key
                    && ticket.code == code(self.id, &ticket.raw),
            )?;
        }
        if approve
            || self
                .private
                .approved
                .as_ref()
                .is_some_and(|active| active.same(ticket))
        {
            self.private.approved = None;
        }
        let response = self
            .invoke::<rl::rpc::ReviewHistory>(rl::ReviewHistoryRequest {
                ticket: ticket.raw.ticket.clone(),
                approve,
            })
            .await?;
        let result = self.center(response.center)?;
        if approve {
            let active = result
                .tickets
                .iter()
                .find(|t| ticket.same(t) && t.state == 2)
                .ok_or(Status::Protocol)?;
            self.private.approved = Some(active.clone());
        }
        Ok(result)
    }

    pub async fn continue_history(&mut self, ticket: &HistoryTicket) -> Result<SecurityCenter> {
        let approved = self
            .private
            .approved
            .as_ref()
            .filter(|a| a.same(ticket))
            .ok_or(Status::PermissionDenied)?
            .clone();
        let raw = approved.raw;
        let batch = self
            .invoke::<rl::rpc::HistoryBatch>(rl::HistoryBatchRequest {
                ticket: raw.ticket.clone(),
            })
            .await?;
        ensure(batch.messages.len() <= 64 && batch.grants.len() <= 64)?;
        let mut grants = Vec::new();
        for m in &batch.messages {
            let key = m.key.ok_or(Status::Protocol)?;
            let room = key.conversation_id;
            let members = [(room >> 32) as i32, room as i32];
            ensure(
                is_private_chat(room)
                    && members.contains(&self.id)
                    && members.contains(&m.sender_id),
            )?;
            let Some(Content::Sealed(env)) = m.body.as_ref().and_then(|b| b.content.as_ref())
            else {
                continue;
            };
            if env.keys.iter().any(|k| k.public_key == raw.target_key) {
                continue;
            }
            let context = Context {
                room,
                author: m.sender_id,
                operation: Some(&m.client_message_id),
            };
            let prior = batch.grants.iter().find(|g| g.key == m.key);
            let row = rl::HistoryGrant {
                key: m.key,
                ticket: raw.ticket.clone(),
                source_key: raw.source_key.clone(),
                ..Default::default()
            };
            // A device may itself have joined midway through a conversation.
            match context.rewrap(&self.private.secret, env, prior, &raw.target_key, row) {
                Ok(grant) => grants.push(grant),
                Err(Status::PermissionDenied) => continue,
                Err(error) => return Err(error),
            }
        }
        let response = self
            .invoke::<rl::rpc::SubmitHistory>(rl::SubmitHistoryRequest {
                ticket: raw.ticket.clone(),
                cursor: batch.cursor,
                grants,
            })
            .await?;
        let result = self.center(response.center)?;
        if !result
            .tickets
            .iter()
            .any(|t| ticket.same(t) && t.state == 2)
        {
            self.private.approved = None;
        }
        Ok(result)
    }

    pub(crate) async fn load_grants(&mut self, output: &Output) -> Result<()> {
        self.private.grants.clear();
        let mut keys = Vec::new();
        let mut add = |m: &rl::ChatMessage| {
            if let Some(Content::Sealed(env)) = m.body.as_ref().and_then(|b| b.content.as_ref()) {
                if !env.keys.iter().any(|k| k.public_key == self.private.public) {
                    if let Some(k) = m.key {
                        keys.push(k);
                    }
                }
            }
        };
        match output {
            Output::GetHistory(page) => page.messages.iter().for_each(&mut add),
            Output::GetUpdates(page) => {
                for event in &page.events {
                    if let Some(rl::sync_event::Update::Message(m)) = &event.update {
                        add(m);
                    }
                }
            }
            Output::ListConversations(page) => page
                .conversations
                .iter()
                .filter_map(|c| c.last_message.as_ref())
                .for_each(&mut add),
            Output::SetMute(result) => {
                if let Some(m) = result
                    .conversation
                    .as_ref()
                    .and_then(|c| c.last_message.as_ref())
                {
                    add(m);
                }
            }
            _ => return Ok(()),
        }
        for chunk in keys.chunks(128) {
            let request = Input::HistoryGrants(rl::HistoryGrantsRequest {
                keys: chunk.to_vec(),
            });
            match self.transport_request(request).await? {
                Output::HistoryGrants(result) => {
                    ensure(result.grants.len() <= chunk.len())?;
                    for grant in result.grants {
                        let k = grant.key.ok_or(Status::Protocol)?;
                        ensure(chunk.contains(&k))?;
                        self.private
                            .grants
                            .insert((k.conversation_id, k.message_id), grant);
                    }
                }
                Output::Error(e) => return Err(classify(&e)),
                _ => return Err(Status::Protocol),
            }
        }
        Ok(())
    }
}
