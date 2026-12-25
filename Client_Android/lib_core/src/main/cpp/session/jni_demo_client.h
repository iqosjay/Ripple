#pragma once

#include <jni.h>

#define FXN_DEMO_CLIENT(RETURN_TYPE, FXN_NAME, ...)             \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                      \
  Java_com_roy_android_ripple_core_DemoClient_##FXN_NAME        \
  (JNIEnv* env, jclass, __VA_ARGS__)

FXN_DEMO_CLIENT(jboolean, nativeTakeInboxChange, jlong handle);
FXN_DEMO_CLIENT(
  jint,
  nativeDirect,
  jlong handle,
  jint method,
  jint peer,
  jbyteArray operation,
  jbyteArray text,
  jbyteArray cursor,
  jlongArray ids,
  jboolean everyone,
  jobject output
);
FXN_DEMO_CLIENT(jint, nativeOpen, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device);
FXN_DEMO_CLIENT(jboolean, nativeValidEmail, jbyteArray address);
FXN_DEMO_CLIENT(jint, nativeContacts, jlong handle, jint method, jlong id, jbyteArray operation, jboolean accept, jobject output);
FXN_DEMO_CLIENT(
  jint,
  nativeGroup,
  jlong handle,
  jint method,
  jint id,
  jbyteArray operation,
  jbyteArray text,
  jbyteArray cursor,
  jbyteArray description,
  jbyteArray avatar,
  jobject output
);
FXN_DEMO_CLIENT(jint, nativeRequestCode, jlong handle, jint id_demo, jbyteArray address, jbyteArray id_operation);
FXN_DEMO_CLIENT(jbyteArray, nativeChallengeId, jlong handle);
FXN_DEMO_CLIENT(jlong, nativeResendAfterMs, jlong handle);
FXN_DEMO_CLIENT(jint, nativeLogin, jlong handle, jbyteArray code);
FXN_DEMO_CLIENT(jint, nativeRegister, jlong handle, jbyteArray address, jbyteArray code, jbyteArray id_challenge, jbyteArray id_operation, jbyteArray password);
FXN_DEMO_CLIENT(jint, nativePasswordLogin, jlong handle, jbyteArray address, jbyteArray password);
FXN_DEMO_CLIENT(jint, nativeResume, jlong handle, jbyteArray token_access);
FXN_DEMO_CLIENT(jint, nativeRefresh, jlong handle, jbyteArray token_refresh, jbyteArray id_operation);
FXN_DEMO_CLIENT(jint, nativeSend, jlong handle, jbyteArray id_message, jbyteArray text);
FXN_DEMO_CLIENT(
  jint,
  nativeSendMedia,
  jlong handle,
  jint peer,
  jbyteArray id_message,
  jbyteArray data,
  jbyteArray type_mime,
  jint width,
  jint height,
  jlong duration_ms
);
FXN_DEMO_CLIENT(jboolean, nativeSupportsProfiles, jlong handle);
FXN_DEMO_CLIENT(jint, nativeFindUser, jlong handle, jint id_user);
FXN_DEMO_CLIENT(jint, nativeUpdateProfile, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar);
FXN_DEMO_CLIENT(jobject, nativeProfile, jlong handle);
FXN_DEMO_CLIENT(jint, nativeDownload, jlong handle, jint peer, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data);
FXN_DEMO_CLIENT(void, nativeCancelTransfer, jlong handle);
FXN_DEMO_CLIENT(jint, nativePoll, jlong handle, jlong after);
FXN_DEMO_CLIENT(jint, nativeAwaitUpdates, jlong handle, jlong after, jint timeout_ms);
FXN_DEMO_CLIENT(void, nativeWake, jlong handle);
FXN_DEMO_CLIENT(jint, nativeLogout, jlong handle);
FXN_DEMO_CLIENT(jint, nativeUserId, jlong handle);
FXN_DEMO_CLIENT(jbyteArray, nativeToken, jlong handle, jboolean refresh);
FXN_DEMO_CLIENT(jint, nativeReportRead, jlong handle, jlongArray ids);
FXN_DEMO_CLIENT(jint, nativeDeleteMessages, jlong handle, jbyteArray id_operation, jlongArray ids, jboolean for_everyone);
FXN_DEMO_CLIENT(jboolean, nativeSupportsMessageEvents, jlong handle);
FXN_DEMO_CLIENT(jobjectArray, nativeUpdates, jlong handle);
FXN_DEMO_CLIENT(jboolean, nativeHasMore, jlong handle);
FXN_DEMO_CLIENT(jboolean, nativeTakeGroupChange, jlong handle);
FXN_DEMO_CLIENT(void, nativeClose, jlong handle);
