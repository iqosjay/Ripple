#include "session_controller.h"

namespace ripple {

session_controller::session_controller(initial_state initial) : phase_(phase::kSignedOut) {
  if (initial_state::kSavedAccount == initial) {
    phase_ = phase::kWaitingResume;
  } else if (initial_state::kAuthenticated == initial) {
    phase_ = phase::kOnline;
  }
}

session_controller::screen session_controller::current_screen() const {
  return phase::kSignedOut == phase_ ? screen::kLogin : screen::kDialogs;
}

std::uint64_t session_controller::attempt() const {
  return attempt_;
}

session_controller::action session_controller::start_refresh() {
  ++attempt_;
  phase_ = phase::kRefreshing;
  return action::kRefresh;
}

session_controller::action session_controller::on_transport_ready() {
  if (phase::kWaitingRefresh == phase_) {
    return start_refresh();
  }
  if (phase::kWaitingResume != phase_) {
    return action::kNone;
  }
  ++attempt_;
  phase_ = phase::kResuming;
  return action::kResume;
}

session_controller::action session_controller::on_transport_lost() {
  if (phase::kSignedOut == phase_) {
    return action::kNone;
  }
  const bool refreshing = phase::kRefreshing == phase_ || phase::kWaitingRefresh == phase_;
  phase_ = refreshing ? phase::kWaitingRefresh : phase::kWaitingResume;
  return action::kRetryLater;
}

session_controller::action session_controller::on_revoked() {
  // The host verifies the account and session ID before requesting a single silent refresh.
  if (phase::kOnline == phase_ || phase::kResuming == phase_) {
    return start_refresh();
  }
  return action::kNone;
}

session_controller::action session_controller::on_reply(std::uint64_t attempt, result outcome) {
  if (attempt != attempt_ || (phase::kResuming != phase_ && phase::kRefreshing != phase_)) {
    return action::kNone;
  }

  if (result::kAccepted == outcome) {
    phase_ = phase::kOnline;
    return action::kSynchronize;
  }
  if (result::kCredentialRejected == outcome) {
    if (phase::kResuming == phase_) {
      return start_refresh();
    }
    return on_logout();
  }
  return on_transport_lost();
}

session_controller::action session_controller::on_logout() {
  if (phase::kSignedOut == phase_) {
    return action::kNone;
  }
  ++attempt_;
  phase_ = phase::kSignedOut;
  return action::kClearSession;
}

}
