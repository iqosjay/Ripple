//! The controller outlives a single transport. Credentials remain owned by Android.
use crate::{guard, next_handle};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Phase {
    SignedOut,
    WaitingResume,
    Resuming,
    WaitingRefresh,
    Refreshing,
    Online,
}

// Keep action and outcome values synchronized with SessionController.java.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    None = 0,
    Resume = 1,
    Refresh = 2,
    RetryLater = 3,
    Synchronize = 4,
    ClearSession = 5,
}

const ACCEPTED: i32 = 0;
const REJECTED: i32 = 1;

struct Controller {
    phase: Phase,
    attempt: i64,
}

impl Controller {
    fn start(&mut self, phase: Phase, action: Action) -> Action {
        self.attempt = self.attempt.wrapping_add(1);
        self.phase = phase;
        action
    }

    fn ready(&mut self) -> Action {
        match self.phase {
            Phase::WaitingRefresh => self.start(Phase::Refreshing, Action::Refresh),
            Phase::WaitingResume => self.start(Phase::Resuming, Action::Resume),
            _ => Action::None,
        }
    }

    fn lost(&mut self) -> Action {
        self.phase = match self.phase {
            Phase::SignedOut => return Action::None,
            Phase::Refreshing | Phase::WaitingRefresh => Phase::WaitingRefresh,
            _ => Phase::WaitingResume,
        };
        Action::RetryLater
    }

    fn revoked(&mut self) -> Action {
        match self.phase {
            Phase::Online | Phase::Resuming => self.start(Phase::Refreshing, Action::Refresh),
            _ => Action::None,
        }
    }

    fn reply(&mut self, attempt: i64, outcome: i32) -> Action {
        if self.attempt != attempt || !matches!(self.phase, Phase::Resuming | Phase::Refreshing) {
            return Action::None;
        }
        match outcome {
            ACCEPTED => {
                self.phase = Phase::Online;
                Action::Synchronize
            }
            REJECTED if self.phase == Phase::Resuming => self.revoked(),
            REJECTED => self.logout(),
            _ => self.lost(),
        }
    }

    fn logout(&mut self) -> Action {
        if self.phase == Phase::SignedOut {
            return Action::None;
        }
        self.start(Phase::SignedOut, Action::ClearSession)
    }
}

static CONTROLLERS: LazyLock<Mutex<HashMap<i64, Controller>>> = LazyLock::new(Mutex::default);

fn apply<T: Default>(handle: i64, f: impl FnOnce(&mut Controller) -> T) -> T {
    guard(T::default(), || {
        let mut states = CONTROLLERS.lock().unwrap_or_else(|e| e.into_inner());
        states.get_mut(&handle).map(f).unwrap_or_default()
    })
}

#[no_mangle]
pub extern "C" fn session_create(initial: i32) -> i64 {
    guard(0, || {
        let phase = match initial {
            0 => Phase::SignedOut,
            1 => Phase::WaitingResume,
            2 => Phase::Online,
            _ => return 0,
        };
        let id = next_handle();
        CONTROLLERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, Controller { phase, attempt: 0 });
        id
    })
}

#[no_mangle]
pub extern "C" fn session_screen(handle: i64) -> i32 {
    apply(handle, |state| i32::from(state.phase != Phase::SignedOut))
}

#[no_mangle]
pub extern "C" fn session_attempt(handle: i64) -> i64 {
    apply(handle, |state| state.attempt)
}

#[no_mangle]
pub extern "C" fn session_ready(handle: i64) -> i32 {
    apply(handle, |state| state.ready() as i32)
}

#[no_mangle]
pub extern "C" fn session_lost(handle: i64) -> i32 {
    apply(handle, |state| state.lost() as i32)
}

#[no_mangle]
pub extern "C" fn session_revoked(handle: i64) -> i32 {
    apply(handle, |state| state.revoked() as i32)
}

#[no_mangle]
pub extern "C" fn session_reply(handle: i64, attempt: i64, outcome: i32) -> i32 {
    apply(handle, |state| state.reply(attempt, outcome) as i32)
}

#[no_mangle]
pub extern "C" fn session_logout(handle: i64) -> i32 {
    apply(handle, |state| state.logout() as i32)
}

#[no_mangle]
pub extern "C" fn session_destroy(handle: i64) {
    guard((), || {
        CONTROLLERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&handle);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_start_and_stale_reply() {
        let h = session_create(1);
        assert_eq!(session_screen(h), 1);
        assert_eq!(session_lost(h), 3);
        assert_eq!(session_ready(h), 1);
        let old = session_attempt(h);
        assert_eq!(session_reply(h, old, 2), 3);
        assert_eq!(session_screen(h), 1);
        assert_eq!(session_ready(h), 1);
        assert_eq!(session_reply(h, old, REJECTED), 0);
        assert_eq!(session_reply(h, session_attempt(h), ACCEPTED), 4);
        session_destroy(h);
        assert_eq!(session_revoked(h), 0);
    }

    #[test]
    fn refresh_survives_reconnect() {
        let h = session_create(1);
        assert_eq!(session_ready(h), 1);
        assert_eq!(session_reply(h, session_attempt(h), REJECTED), 2);
        let old = session_attempt(h);
        assert_eq!(session_revoked(h), 0);
        assert_eq!(session_lost(h), 3);
        assert_eq!(session_ready(h), 2);
        assert_eq!(session_reply(h, old, REJECTED), 0);
        assert_eq!(session_reply(h, session_attempt(h), ACCEPTED), 4);
        assert_eq!(session_screen(h), 1);
        session_destroy(h);
    }

    #[test]
    fn only_a_second_explicit_rejection_signs_out() {
        let h = session_create(1);
        assert_eq!(session_ready(h), 1);
        assert_eq!(session_reply(h, session_attempt(h), REJECTED), 2);
        assert_eq!(session_screen(h), 1);
        assert_eq!(session_reply(h, session_attempt(h), REJECTED), 5);
        assert_eq!(session_screen(h), 0);
        assert_eq!(session_ready(h), 0);
        session_destroy(h);
    }

    #[test]
    fn sign_out_discards_inflight_refresh() {
        let new = session_create(0);
        assert_eq!(session_screen(new), 0);
        assert_eq!(session_ready(new), 0);
        session_destroy(new);
        let h = session_create(2);
        assert_eq!(session_revoked(h), 2);
        let old = session_attempt(h);
        assert_eq!(session_logout(h), 5);
        assert_eq!(session_reply(h, old, ACCEPTED), 0);
        assert_eq!(session_lost(h), 0);
        assert_eq!(session_screen(h), 0);
        session_destroy(h);
    }
}
