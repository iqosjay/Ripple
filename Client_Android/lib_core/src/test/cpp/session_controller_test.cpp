#include "session_controller_test.h"

#include <cstdlib>

#include "session/session_controller.h"

namespace ripple::test {
namespace {

using action = session_controller::action;
using initial_state = session_controller::initial_state;
using result = session_controller::result;
using screen = session_controller::screen;

void require(bool condition) {
  if (!condition) {
    std::abort();
  }
}

void check_offline_start() {
  session_controller controller(initial_state::kSavedAccount);
  require(screen::kDialogs == controller.current_screen());
  require(action::kRetryLater == controller.on_transport_lost());
  require(screen::kDialogs == controller.current_screen());
  require(action::kResume == controller.on_transport_ready());
  const auto attempt_first = controller.attempt();
  require(action::kRetryLater == controller.on_reply(attempt_first, result::kTemporaryFailure));
  require(screen::kDialogs == controller.current_screen());
  require(action::kResume == controller.on_transport_ready());
  require(action::kNone == controller.on_reply(attempt_first, result::kCredentialRejected));
  require(action::kSynchronize == controller.on_reply(controller.attempt(), result::kAccepted));
}

void check_refresh() {
  session_controller controller(initial_state::kSavedAccount);
  require(action::kResume == controller.on_transport_ready());
  require(action::kRefresh == controller.on_reply(controller.attempt(), result::kCredentialRejected));
  const auto attempt_first = controller.attempt();
  require(action::kNone == controller.on_revoked());
  require(action::kRetryLater == controller.on_transport_lost());
  require(screen::kDialogs == controller.current_screen());
  require(action::kRefresh == controller.on_transport_ready());
  require(action::kNone == controller.on_reply(attempt_first, result::kCredentialRejected));
  require(action::kSynchronize == controller.on_reply(controller.attempt(), result::kAccepted));
  require(screen::kDialogs == controller.current_screen());
}

void check_final_rejection() {
  session_controller controller(initial_state::kSavedAccount);
  require(action::kResume == controller.on_transport_ready());
  require(action::kRefresh == controller.on_reply(controller.attempt(), result::kCredentialRejected));
  require(screen::kDialogs == controller.current_screen());
  require(action::kClearSession == controller.on_reply(controller.attempt(), result::kCredentialRejected));
  require(screen::kLogin == controller.current_screen());
  require(action::kNone == controller.on_transport_ready());
}

void check_logout_during_refresh() {
  session_controller controller(initial_state::kAuthenticated);
  require(action::kRefresh == controller.on_revoked());
  const auto attempt_pending = controller.attempt();
  require(action::kClearSession == controller.on_logout());
  require(action::kNone == controller.on_reply(attempt_pending, result::kAccepted));
  require(action::kNone == controller.on_transport_lost());
  require(screen::kLogin == controller.current_screen());
}

}

void check_session_controller() {
  session_controller controller_first_launch(initial_state::kNoAccount);
  require(screen::kLogin == controller_first_launch.current_screen());
  require(action::kNone == controller_first_launch.on_transport_ready());
  check_offline_start();
  check_refresh();
  check_final_rejection();
  check_logout_during_refresh();
}

}
