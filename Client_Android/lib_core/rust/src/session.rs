//! The controller outlives a single transport. Credentials remain owned by Android.
use crate::{guard, next_handle};
use jni::{objects::JClass, JNIEnv};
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
    fn new(initial: i32) -> Option<Self> {
        let phase = match initial {
            0 => Phase::SignedOut,
            1 => Phase::WaitingResume,
            2 => Phase::Online,
            _ => return None,
        };
        Some(Self { phase, attempt: 0 })
    }

    fn screen(&self) -> i32 {
        i32::from(self.phase != Phase::SignedOut)
    }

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

pub(super) fn create(initial: i32) -> i64 {
    guard(0, || {
        let Some(controller) = Controller::new(initial) else {
            return 0;
        };
        let id = next_handle();
        CONTROLLERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, controller);
        id
    })
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_create"]
pub extern "system" fn session_create(_env: JNIEnv, _class: JClass, initial: i32) -> i64 {
    create(initial)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_screen"]
pub extern "system" fn session_screen(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    apply(handle, |state| state.screen())
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_attempt"]
pub extern "system" fn session_attempt(_env: JNIEnv, _class: JClass, handle: i64) -> i64 {
    apply(handle, |state| state.attempt)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_ready"]
pub extern "system" fn session_ready(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    apply(handle, |state| state.ready() as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_lost"]
pub extern "system" fn session_lost(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    apply(handle, |state| state.lost() as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_revoked"]
pub extern "system" fn session_revoked(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    apply(handle, |state| state.revoked() as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_reply"]
pub extern "system" fn session_reply(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
    attempt: i64,
    outcome: i32,
) -> i32 {
    apply(handle, |state| state.reply(attempt, outcome) as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_logout"]
pub extern "system" fn session_logout(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    apply(handle, |state| state.logout() as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_SessionController_destroy"]
pub extern "system" fn session_destroy(_env: JNIEnv, _class: JClass, handle: i64) {
    destroy(handle)
}

pub(super) fn destroy(handle: i64) {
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
        let mut state = Controller::new(1).unwrap();
        assert_eq!(state.screen(), 1);
        assert_eq!(state.lost(), Action::RetryLater);
        assert_eq!(state.ready(), Action::Resume);
        let old = state.attempt;
        assert_eq!(state.reply(old, 2), Action::RetryLater);
        assert_eq!(state.screen(), 1);
        assert_eq!(state.ready(), Action::Resume);
        assert_eq!(state.reply(old, REJECTED), Action::None);
        assert_eq!(state.reply(state.attempt, ACCEPTED), Action::Synchronize);
    }

    #[test]
    fn refresh_survives_reconnect() {
        let mut state = Controller::new(1).unwrap();
        assert_eq!(state.ready(), Action::Resume);
        assert_eq!(state.reply(state.attempt, REJECTED), Action::Refresh);
        let old = state.attempt;
        assert_eq!(state.revoked(), Action::None);
        assert_eq!(state.lost(), Action::RetryLater);
        assert_eq!(state.ready(), Action::Refresh);
        assert_eq!(state.reply(old, REJECTED), Action::None);
        assert_eq!(state.reply(state.attempt, ACCEPTED), Action::Synchronize);
        assert_eq!(state.screen(), 1);
    }

    #[test]
    fn only_a_second_explicit_rejection_signs_out() {
        let mut state = Controller::new(1).unwrap();
        assert_eq!(state.ready(), Action::Resume);
        assert_eq!(state.reply(state.attempt, REJECTED), Action::Refresh);
        assert_eq!(state.screen(), 1);
        assert_eq!(state.reply(state.attempt, REJECTED), Action::ClearSession);
        assert_eq!(state.screen(), 0);
        assert_eq!(state.ready(), Action::None);
    }

    #[test]
    fn sign_out_discards_inflight_refresh() {
        let mut new = Controller::new(0).unwrap();
        assert_eq!(new.screen(), 0);
        assert_eq!(new.ready(), Action::None);
        let mut state = Controller::new(2).unwrap();
        assert_eq!(state.revoked(), Action::Refresh);
        let old = state.attempt;
        assert_eq!(state.logout(), Action::ClearSession);
        assert_eq!(state.reply(old, ACCEPTED), Action::None);
        assert_eq!(state.lost(), Action::None);
        assert_eq!(state.screen(), 0);
    }

    #[test]
    fn destroyed_handles_reject_late_callbacks() {
        assert_eq!(create(-1), 0);
        let handle = create(2);
        assert_ne!(handle, 0);
        assert_eq!(apply(handle, |state| state.screen()), 1);
        destroy(handle);
        assert_eq!(apply(handle, |state| state.revoked() as i32), 0);
    }
}
