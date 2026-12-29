//! Only the server may turn a terminal signaling transition into a chat item.
use super::{database, rl, Calls, ErrorCode, MysqlMessages, Pool, PrivateChat, Result};
use crate::service::change_events::ChangeEvents;
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Finished {
    pub(super) caller: i32,
    pub(super) callee: i32,
    pub(super) ended_at: i64,
    pub(super) details: rl::CallRecord,
}

impl Finished {
    pub(super) fn save(&self, pool: &Pool) -> Result<()> {
        let pair = PrivateChat::new([self.caller, self.callee]).map_err(|_| ErrorCode::Internal)?;
        MysqlMessages::friends(pool.clone(), pair).record_call(
            self.caller,
            self.ended_at,
            &self.details,
        )
    }
}

impl Calls {
    // One consumer owns the head until commit. A retry uses the same call ID and timestamps.
    pub(crate) async fn deliver_records(&self, pool: &Pool, events: &ChangeEvents) {
        let wake = self.registry().records_ready.clone();
        loop {
            let next = self.registry().pending.front().cloned();
            let Some(record) = next else {
                wake.notified().await;
                continue;
            };
            let pool = pool.clone();
            let members = [record.caller, record.callee];
            match database::run(move || Ok(record.save(&pool))).await {
                Ok(Ok(())) => events.publish(&members),
                Err(_) | Ok(Err(ErrorCode::Unavailable)) => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                // A revoked relationship or conflicting ID must not block unrelated calls.
                Ok(Err(_)) => {}
            }
            self.registry().pending.pop_front();
        }
    }
}
