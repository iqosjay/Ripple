use ripple_wire::pb::ErrorCode;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(super) const COOLDOWN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct RateLimiter {
    last_sent: Mutex<HashMap<i32, Instant>>,
}

impl RateLimiter {
    pub(super) fn reserve<T>(
        &self,
        user_id: i32,
        prepare: impl FnOnce() -> Result<T, ErrorCode>,
    ) -> Result<T, ErrorCode> {
        let mut last_sent = self.last_sent.lock().map_err(|_| ErrorCode::Internal)?;
        if last_sent
            .get(&user_id)
            .is_some_and(|last| last.elapsed() < COOLDOWN)
        {
            return Err(ErrorCode::RateLimited);
        }
        // A failed local preparation must not consume the user's retry window.
        let value = prepare()?;
        last_sent.insert(user_id, Instant::now());
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_successful_preparation_consumes_the_window() {
        let limiter = RateLimiter::default();
        let failure = limiter.reserve::<()>(42, || Err(ErrorCode::Internal));
        assert_eq!(failure, Err(ErrorCode::Internal));
        assert_eq!(limiter.reserve(42, || Ok(())), Ok(()));
        let repeated = limiter.reserve::<()>(42, || panic!("Unexpected code generation"));
        assert_eq!(repeated, Err(ErrorCode::RateLimited));
        assert_eq!(limiter.reserve(7, || Ok(())), Ok(()));
    }
}
