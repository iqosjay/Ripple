//! Only a wakeup lives in memory. A bounded pair of consumers drain the
//! durable queue on startup, after admission, and after missed wakeups.
use super::change_events::ChangeEvents;
use crate::{common::clock::unix_millis, repository::mysql_messages::MysqlMessages};
use mysql::Pool;
use std::time::Duration;
use tokio::{
    sync::Notify,
    task::spawn_blocking,
    time::{sleep, timeout},
};

#[derive(Default)]
pub(super) struct Delivery {
    ready: Notify,
}

impl Delivery {
    pub(super) fn wake(&self) {
        self.ready.notify_one();
    }

    pub(super) async fn run(&self, pool: &Pool, inbox: &ChangeEvents) {
        tokio::join!(
            self.consume(pool, inbox),
            self.consume(pool, inbox),
            monitor(pool)
        );
    }

    async fn consume(&self, pool: &Pool, inbox: &ChangeEvents) {
        loop {
            let db = pool.clone();
            match spawn_blocking(move || MysqlMessages::deliver_next(&db)).await {
                Ok(Ok(Some(recipients))) => inbox.publish(&recipients),
                Ok(Ok(None)) => {
                    let _ = timeout(Duration::from_secs(2), self.ready.notified()).await;
                }
                _ => sleep(Duration::from_millis(500)).await,
            }
        }
    }
}

async fn monitor(pool: &Pool) {
    loop {
        sleep(Duration::from_secs(30)).await;
        let db = pool.clone();
        match spawn_blocking(move || MysqlMessages::backlog(&db)).await {
            Ok(Ok((count, bytes, oldest))) => {
                let age = unix_millis().saturating_sub(oldest);
                if count > 0 && age >= 30_000 {
                    eprintln!(
                        "Private delivery backlog: jobs={count} bytes={bytes} oldest_ms={age}"
                    );
                }
            }
            _ => eprintln!("Private delivery backlog unavailable"),
        }
    }
}
