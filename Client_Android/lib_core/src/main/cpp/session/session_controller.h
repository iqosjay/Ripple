#pragma once

#include <cstdint>

namespace ripple {

// Run on one executor. The host owns the credentials and performs the requested actions.
class session_controller {
 public:
  enum class initial_state {
    kNoAccount,
    kSavedAccount,
    kAuthenticated
  };

  enum class screen {
    kLogin,
    kDialogs
  };

  enum class action {
    kNone,
    kResume,
    kRefresh,
    kRetryLater,
    kSynchronize,
    kClearSession
  };

  enum class result {
    kAccepted,
    kCredentialRejected,
    kTemporaryFailure
  };

  explicit session_controller(initial_state initial);

  screen current_screen() const;
  std::uint64_t attempt() const;
  action on_transport_ready();
  action on_transport_lost();
  action on_revoked();
  action on_reply(std::uint64_t attempt, result outcome);
  action on_logout();

 private:
  enum class phase {
    kSignedOut,
    kWaitingResume,
    kResuming,
    kWaitingRefresh,
    kRefreshing,
    kOnline
  };

  action start_refresh();

  phase phase_;                // Keep the pending auth step across transient failures.
  std::uint64_t attempt_ = 0;  // Ignore stale replies after retries, disconnects or logout.
};

}
