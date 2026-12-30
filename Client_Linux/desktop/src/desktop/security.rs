//! Keep public UI state separate from the device keys held by the core.
use super::*;
use ripple_client_core::{HistoryTicket, SecurityCenter};

#[derive(Default)]
pub(super) struct Security {
    center: Option<SecurityCenter>,
    approved: Option<HistoryTicket>,
    last: Value,
}

impl Security {
    pub(super) fn disconnected(&mut self) {
        self.approved = None;
        self.center = None;
        self.last = Value::Null;
    }

    pub(super) fn uninitialized(&self) -> bool {
        self.last.is_null()
    }

    pub(super) fn uploading(&self) -> bool {
        self.approved.is_some()
    }

    // A reconnect or an update from the server cannot start or redirect a local transfer.
    fn update(&mut self, center: SecurityCenter) -> bool {
        self.approved = self.approved.take().and_then(|accepted| {
            center
                .tickets
                .iter()
                .find(|t| {
                    t.state == 2
                        && t.source == center.platform
                        && t.id == accepted.id
                        && t.target == accepted.target
                        && t.source == accepted.source
                        && !t.code.is_empty()
                        && t.code == accepted.code
                })
                .cloned()
        });
        let restored = center.tickets.iter().any(|ticket| {
            ticket.state >= 3
                && ticket.count > 0
                && ticket.target == center.platform
                && self.center.as_ref().is_none_or(|old| {
                    !old.tickets
                        .iter()
                        .any(|t| t.id == ticket.id && t.state >= 3)
                })
        });
        self.center = Some(center);
        restored
    }

    fn snapshot(&self) -> Value {
        let Some(center) = &self.center else {
            return json!({"event":"security","available":false});
        };
        let devices: Vec<_> = center
            .devices
            .iter()
            .map(|d| json!({"platform":d.platform,"login":d.login_ms}))
            .collect();
        let requests: Vec<_> = center
            .tickets
            .iter()
            .map(|t| {
                let active = self.approved.as_ref().is_some_and(|a| a.id == t.id);
                let code = if matches!(t.state, 1 | 2) {
                    t.code.as_str()
                } else {
                    ""
                };
                json!({
                    "id":t.id, "source":t.source, "target":t.target,
                    "created":t.created_ms, "expires":t.expires_ms, "state":t.state,
                    "count":t.count, "code":code, "active":active
                })
            })
            .collect();
        json!({"event":"security","available":true,"platform":center.platform,
               "devices":devices,"tickets":requests})
    }

    fn publish(&mut self) {
        let snapshot = self.snapshot();
        if self.last != snapshot {
            emit(snapshot.clone());
            self.last = snapshot;
        }
    }
}

impl Session {
    fn update_security(&mut self, center: SecurityCenter) {
        if self.security.update(center) {
            // The normal history merge retains older pages. Drop only this cached private window
            // so opening older messages again will use the newly authorized decryption grants.
            if self.room > 1 {
                self.history = chat::History::default();
                self.reload = true;
            }
            self.dirty = true;
        }
        self.security.publish();
    }

    pub(super) fn security_refresh(&mut self, c: &mut Client) -> Result {
        match c.security_center() {
            Ok(center) => self.update_security(center),
            Err(Status::Unsupported | Status::Unavailable | Status::RateLimited) => {
                self.security.center = None;
                self.security.approved = None;
                self.security.publish();
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub(super) fn security_action(&mut self, c: &mut Client, cmd: &Request) -> Result {
        if cmd.op() == "security_refresh" {
            return self.security_refresh(c);
        }
        let center = self.security.center.as_ref().ok_or(Status::Unavailable)?;
        let next = match cmd.op() {
            "history_request" => {
                let source = cmd.int("source")?;
                if source == center.platform || !center.devices.iter().any(|d| d.platform == source)
                {
                    return Err(Status::Invalid);
                }
                c.request_history(source)?
            }
            "history_review" => {
                let id = cmd.string("ticket")?;
                let approve = cmd.0["approve"].as_bool().ok_or(Status::Invalid)?;
                let ticket = center
                    .tickets
                    .iter()
                    .find(|t| t.id == id && matches!(t.state, 1 | 2))
                    .ok_or(Status::NotFound)?;
                if approve
                    && (ticket.source != center.platform
                        || ticket.code.is_empty()
                        || cmd.string("code")? != ticket.code)
                {
                    return Err(Status::PermissionDenied);
                }
                // The core has one approval per live connection. Never resume a previous
                // transfer silently when a second request or a cancellation supersedes it.
                self.security.approved = None;
                let response = c.review_history(ticket, approve)?;
                if approve {
                    self.security.approved = Some(ticket.clone());
                }
                response
            }
            _ => return Err(Status::Invalid),
        };
        self.update_security(next);
        Ok(())
    }

    pub(super) fn security_batch(&mut self, c: &mut Client) -> Result {
        let Some(ticket) = self.security.approved.take() else {
            return Ok(());
        };
        match c.continue_history(&ticket) {
            Ok(center) => {
                self.security.approved = Some(ticket);
                self.update_security(center);
            }
            Err(error) => {
                self.security.publish();
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center(source: i32, state: i32) -> SecurityCenter {
        SecurityCenter {
            platform: 5,
            tickets: vec![HistoryTicket {
                id: "test".into(),
                source,
                target: if source == 5 { 2 } else { 5 },
                state,
                count: 1,
                code: "synthetic".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn only_the_checked_transfer_can_continue_and_reconnect_requires_consent() {
        let mut session = Security::default();
        let mut active = center(5, 2);
        session.update(active.clone());
        assert!(!session.uploading());
        session.approved = active.tickets.first().cloned();
        session.update(active.clone());
        assert!(session.uploading());
        session.disconnected();
        session.update(active.clone());
        assert!(!session.uploading());
        session.approved = active.tickets.first().cloned();
        active.tickets[0].code = "changed".into();
        session.update(active);
        assert!(!session.uploading());
    }

    #[test]
    fn restored_history_invalidates_only_the_receiving_window_once() {
        let mut session = Security::default();
        for state in 3..=5 {
            assert!(!session.update(center(2, 1)));
            assert!(session.update(center(2, state)));
            assert!(!session.update(center(2, state)));
        }
        assert_eq!(session.snapshot()["tickets"][0]["code"], "");
        assert!(!session.update(center(5, 3)));
    }
}
