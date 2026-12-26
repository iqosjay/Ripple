#pragma once

#include <jni.h>

#define FXN_RIPPLE_CLIENT(RETURN_TYPE, FXN_NAME, ...)             \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                      \
  Java_com_roy_android_ripple_core_RippleClient_##FXN_NAME        \
  (JNIEnv* env, jclass, __VA_ARGS__)

FXN_RIPPLE_CLIENT(jboolean, nativeTakeInboxChange, jlong handle);
FXN_RIPPLE_CLIENT(
  jint,
  nativeDialogs,
  jlong handle,
  jint room,
  jlong revision,
  jbyteArray draft,
  jint mask,
  jint flags,
  jlong hidden_through,
  jobject output
);
FXN_RIPPLE_CLIENT(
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
  jlong around,
  jlong after,
  jobject output
);
FXN_RIPPLE_CLIENT(jint, nativeOpen, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device);
FXN_RIPPLE_CLIENT(jboolean, nativeValidEmail, jbyteArray address);
FXN_RIPPLE_CLIENT(jint, nativeContacts, jlong handle, jint method, jlong id, jbyteArray operation, jboolean accept, jobject output);
FXN_RIPPLE_CLIENT(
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
  jlong around,
  jlong after,
  jobject output
);
FXN_RIPPLE_CLIENT(jint, nativeRequestCode, jlong handle, jbyteArray address, jbyteArray id_operation);
FXN_RIPPLE_CLIENT(jbyteArray, nativeChallengeId, jlong handle);
FXN_RIPPLE_CLIENT(jlong, nativeResendAfterMs, jlong handle);
FXN_RIPPLE_CLIENT(
  jint,
  nativeRegister,
  jlong handle,
  jbyteArray address,
  jbyteArray code,
  jbyteArray id_challenge,
  jbyteArray id_operation,
  jbyteArray password
);
FXN_RIPPLE_CLIENT(jint, nativePasswordLogin, jlong handle, jbyteArray address, jbyteArray password);
FXN_RIPPLE_CLIENT(jint, nativeResume, jlong handle, jbyteArray token_access);
FXN_RIPPLE_CLIENT(jint, nativeRefresh, jlong handle, jbyteArray token_refresh, jbyteArray id_operation);
FXN_RIPPLE_CLIENT(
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
FXN_RIPPLE_CLIENT(jboolean, nativeSupportsProfiles, jlong handle);
FXN_RIPPLE_CLIENT(jint, nativeFindUser, jlong handle, jint id_user);
FXN_RIPPLE_CLIENT(jint, nativeUpdateProfile, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar);
FXN_RIPPLE_CLIENT(jobject, nativeProfile, jlong handle);
FXN_RIPPLE_CLIENT(jint, nativeDownload, jlong handle, jint peer, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data);
FXN_RIPPLE_CLIENT(void, nativeCancelTransfer, jlong handle);
FXN_RIPPLE_CLIENT(jint, nativePoll, jlong handle, jlong after);
FXN_RIPPLE_CLIENT(jint, nativeAwaitUpdates, jlong handle, jlong after, jint timeout_ms);
FXN_RIPPLE_CLIENT(void, nativeWake, jlong handle);
FXN_RIPPLE_CLIENT(jint, nativeLogout, jlong handle);
FXN_RIPPLE_CLIENT(jint, nativeUserId, jlong handle);
FXN_RIPPLE_CLIENT(jbyteArray, nativeToken, jlong handle, jboolean refresh);
FXN_RIPPLE_CLIENT(jboolean, nativeTakeGroupChange, jlong handle);
FXN_RIPPLE_CLIENT(void, nativeClose, jlong handle);
