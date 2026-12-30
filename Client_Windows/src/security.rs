//! Keep approval local to the connection on which the user checked the code.
use super::*;
use ripple_client_core::{HistoryTicket, MessageIssue, SecurityCenter};

#[derive(Default)]
pub(super) struct Jobs {
    pub(super) groups: VecDeque<Room>,
    pub(super) next: Option<HistoryTicket>,
    completed: HashSet<String>,
}

pub(super) fn missing(client: &Client, message: &rl::ChatMessage) -> bool {
    client.message_issues().get(message) == Some(MessageIssue::MissingKey)
}

impl Jobs {
    fn update(&mut self, state: &SecurityCenter) -> bool {
        // The server's "in progress" flag alone never authorizes a background transfer.
        self.next = self.next.take().and_then(|checked| {
            state
                .tickets
                .iter()
                .find(|t| {
                    t.state == 2
                        && t.source == state.platform
                        && t.id == checked.id
                        && t.source == checked.source
                        && t.target == checked.target
                        && t.raw.source_key == checked.raw.source_key
                        && t.raw.target_key == checked.raw.target_key
                        && t.raw.ticket == checked.raw.ticket
                        && !t.code.is_empty()
                        && t.code == checked.code
                })
                .cloned()
        });
        let completed: HashSet<_> = state
            .tickets
            .iter()
            .filter(|t| t.state >= 3 && t.count > 0 && t.target == state.platform)
            .map(|t| t.id.clone())
            .collect();
        let changed = !completed.is_subset(&self.completed);
        self.completed = completed;
        changed
    }
}

impl Worker {
    pub(super) fn restore_history_markers(&mut self, uid: i32) {
        self.center.completed = self
            .db
            .get::<Vec<String>>(&format!("{uid}.restored"))
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .collect();
    }

    pub(super) fn sync_security(&mut self, client: &mut Client) -> Rpc<bool> {
        match client.security_center() {
            Ok(state) => Ok(self.update_security(state)),
            Err(Status::Unsupported | Status::Unavailable | Status::RateLimited) => {
                self.notify.send(Event::SecurityUnavailable);
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn update_security(&mut self, state: SecurityCenter) -> bool {
        let restored = self.center.update(&state);
        if restored {
            // Drop only cached pages. Drafts, profile data and unrelated settings stay intact.
            let ids: Vec<_> = self.center.completed.iter().cloned().collect();
            if self.db.clear_history_pages().is_err()
                || self
                    .db
                    .put(&format!("{}.restored", self.db.id.uid), &ids)
                    .is_err()
            {
                self.notify
                    .send(Event::Info("无法刷新本机的历史记录缓存。"));
            }
            self.notify.send(Event::HistoryRestored);
        }
        let active = self.center.next.as_ref().map(|t| t.id.clone());
        self.notify.send(Event::Security(state, active));
        restored
    }

    pub(super) fn transfer_batch(&mut self, client: &mut Client, ticket: HistoryTicket) -> Rpc {
        match client.continue_history(&ticket) {
            Ok(state) => {
                self.center.next = Some(ticket);
                self.update_security(state);
            }
            Err(
                Status::PermissionDenied
                | Status::NotFound
                | Status::Invalid
                | Status::RateLimited
                | Status::Unavailable,
            ) => {
                self.notify
                    .send(Event::Info("同步已暂停，请重新核对两台设备的安全码。"));
                self.sync_security(client)?;
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    pub(super) fn load_applications(&mut self, c: &mut Client, r: Room) -> Rpc {
        let rows = match c.group(
            Method::ListJoinApplications as i32,
            -r,
            &[],
            "",
            &[],
            "",
            &[],
            0,
            0,
        ) {
            Ok(R::ListJoinApplications(page)) => page.applications,
            Ok(_) => return Err(Status::Protocol),
            Err(Status::PermissionDenied | Status::NotFound) => Vec::new(),
            Err(e) => return Err(e),
        };
        if !self.profile_changes(c) {
            self.notify.send(Event::GroupRequests(r, rows));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_never_authorizes_itself_or_transfers_to_another_ticket() {
        let mut jobs = Jobs::default();
        let ticket = HistoryTicket {
            id: "first".to_owned(),
            state: 2,
            source: 3,
            target: 1,
            code: "1111 2222 3333".into(),
            ..Default::default()
        };
        let mut state = SecurityCenter {
            platform: 3,
            tickets: vec![ticket.clone()],
            ..Default::default()
        };
        assert!(!jobs.update(&state));
        assert!(jobs.next.is_none());
        jobs.next = Some(ticket.clone());
        jobs.update(&state);
        assert!(jobs.next.is_some());
        state.tickets[0].code = "4444 5555 6666".into();
        jobs.update(&state);
        assert!(jobs.next.is_none());
        jobs.next = Some(ticket);
        state.tickets[0].id = "another".into();
        jobs.update(&state);
        assert!(jobs.next.is_none());
        state.platform = 1;
        state.tickets[0].state = 3;
        state.tickets[0].count = 1;
        assert!(jobs.update(&state));
        assert!(!jobs.update(&state));
    }
}
