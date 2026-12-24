#pragma once

#include <jni.h>

#define FXN_SESSION_CONTROLLER(RETURN_TYPE, FXN_NAME, ...)        \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                        \
  Java_com_roy_android_ripple_core_SessionController_##FXN_NAME   \
  (JNIEnv*, jclass, __VA_ARGS__)

FXN_SESSION_CONTROLLER(jlong, create, jint state_initial);
FXN_SESSION_CONTROLLER(jint, screen, jlong handle);
FXN_SESSION_CONTROLLER(jlong, attempt, jlong handle);
FXN_SESSION_CONTROLLER(jint, ready, jlong handle);
FXN_SESSION_CONTROLLER(jint, lost, jlong handle);
FXN_SESSION_CONTROLLER(jint, revoked, jlong handle);
FXN_SESSION_CONTROLLER(jint, reply, jlong handle, jlong attempt, jint result);
FXN_SESSION_CONTROLLER(jint, logout, jlong handle);
FXN_SESSION_CONTROLLER(void, destroy, jlong handle);
