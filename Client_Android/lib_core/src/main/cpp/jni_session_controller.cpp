#include "jni_session_controller.h"

// Keep the Java ABI stable. The Rust static library owns all state behind these entry points.
extern "C" jlong session_create(jint state_initial);
extern "C" jint session_screen(jlong handle);
extern "C" jlong session_attempt(jlong handle);
extern "C" jint session_ready(jlong handle);
extern "C" jint session_lost(jlong handle);
extern "C" jint session_revoked(jlong handle);
extern "C" jint session_reply(jlong handle, jlong attempt, jint result);
extern "C" jint session_logout(jlong handle);
extern "C" void session_destroy(jlong handle);

FXN_SESSION_CONTROLLER(jlong, create, jint state_initial) {
  return session_create(state_initial);
}

FXN_SESSION_CONTROLLER(jint, screen, jlong handle) {
  return session_screen(handle);
}

FXN_SESSION_CONTROLLER(jlong, attempt, jlong handle) {
  return session_attempt(handle);
}

FXN_SESSION_CONTROLLER(jint, ready, jlong handle) {
  return session_ready(handle);
}

FXN_SESSION_CONTROLLER(jint, lost, jlong handle) {
  return session_lost(handle);
}

FXN_SESSION_CONTROLLER(jint, revoked, jlong handle) {
  return session_revoked(handle);
}

FXN_SESSION_CONTROLLER(jint, reply, jlong handle, jlong attempt, jint result) {
  return session_reply(handle, attempt, result);
}

FXN_SESSION_CONTROLLER(jint, logout, jlong handle) {
  return session_logout(handle);
}

FXN_SESSION_CONTROLLER(void, destroy, jlong handle) {
  session_destroy(handle);
}
