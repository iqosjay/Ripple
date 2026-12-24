#pragma once

#include <jni.h>

#define FXN_RIPPLE_CORE(RETURN_TYPE, FXN_NAME, ...)               \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                        \
  Java_com_roy_android_ripple_core_RippleCore_##FXN_NAME          \
  (JNIEnv* env, jclass, __VA_ARGS__)

FXN_RIPPLE_CORE(jint, probe, jstring ip, jint port, jbyteArray pem_ca, jbyteArray id_device);
FXN_RIPPLE_CORE(jboolean, verifyDebugPassword, jbyteArray input);
