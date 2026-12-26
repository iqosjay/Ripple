#include "jni_session_controller.h"

#include <cstdint>

#include <new>

#include "session/session_controller.h"

namespace {

using ripple::session_controller;

session_controller* controller(jlong handle) {
  return reinterpret_cast<session_controller*>(handle);
}

}

FXN_SESSION_CONTROLLER(jlong, create, jint state_initial) {
  const auto state = static_cast<session_controller::initial_state>(state_initial);
  return reinterpret_cast<jlong>(new (std::nothrow) session_controller(state));
}

FXN_SESSION_CONTROLLER(jint, screen, jlong handle) {
  return static_cast<jint>(controller(handle)->current_screen());
}

FXN_SESSION_CONTROLLER(jlong, attempt, jlong handle) {
  return static_cast<jlong>(controller(handle)->attempt());
}

FXN_SESSION_CONTROLLER(jint, ready, jlong handle) {
  return static_cast<jint>(controller(handle)->on_transport_ready());
}

FXN_SESSION_CONTROLLER(jint, lost, jlong handle) {
  return static_cast<jint>(controller(handle)->on_transport_lost());
}

FXN_SESSION_CONTROLLER(jint, revoked, jlong handle) {
  return static_cast<jint>(controller(handle)->on_revoked());
}

FXN_SESSION_CONTROLLER(jint, reply, jlong handle, jlong attempt, jint result) {
  return static_cast<jint>(controller(handle)->on_reply(static_cast<std::uint64_t>(attempt), static_cast<session_controller::result>(result)));
}

FXN_SESSION_CONTROLLER(jint, logout, jlong handle) {
  return static_cast<jint>(controller(handle)->on_logout());
}

FXN_SESSION_CONTROLLER(void, destroy, jlong handle) {
  delete controller(handle);
}
