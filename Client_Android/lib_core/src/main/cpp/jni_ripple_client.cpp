#include "jni_ripple_client.h"

// Keep the Java ABI stable. The Rust static library owns all state behind these entry points.
extern "C" jboolean ripple_take_inbox_change(JNIEnv* env, jlong handle);
extern "C" jint ripple_dialogs(
  JNIEnv* env,
  jlong handle,
  jint room,
  jlong revision,
  jbyteArray draft,
  jint mask,
  jint flags,
  jlong hidden_through,
  jobject output
);
extern "C" jint ripple_direct(
  JNIEnv* env,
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
extern "C" jint ripple_open(JNIEnv* env, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device);
extern "C" jboolean ripple_valid_email(JNIEnv* env, jbyteArray address);
extern "C" jint ripple_contacts(JNIEnv* env, jlong handle, jint method, jlong id, jbyteArray operation, jboolean accept, jobject output);
extern "C" jint ripple_group(
  JNIEnv* env,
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
extern "C" jint ripple_request_code(JNIEnv* env, jlong handle, jbyteArray address, jbyteArray id_operation);
extern "C" jbyteArray ripple_challenge_id(JNIEnv* env, jlong handle);
extern "C" jlong ripple_resend_after_ms(JNIEnv* env, jlong handle);
extern "C" jint ripple_register(
  JNIEnv* env,
  jlong handle,
  jbyteArray address,
  jbyteArray code,
  jbyteArray id_challenge,
  jbyteArray id_operation,
  jbyteArray password
);
extern "C" jint ripple_password_login(JNIEnv* env, jlong handle, jbyteArray address, jbyteArray password);
extern "C" jint ripple_resume(JNIEnv* env, jlong handle, jbyteArray token_access);
extern "C" jint ripple_refresh(JNIEnv* env, jlong handle, jbyteArray token_refresh, jbyteArray id_operation);
extern "C" jint ripple_send_media(
  JNIEnv* env,
  jlong handle,
  jint peer,
  jbyteArray id_message,
  jbyteArray data,
  jbyteArray type_mime,
  jint width,
  jint height,
  jlong duration_ms
);
extern "C" jboolean ripple_supports_profiles(JNIEnv* env, jlong handle);
extern "C" jint ripple_find_user(JNIEnv* env, jlong handle, jint id_user);
extern "C" jint ripple_update_profile(JNIEnv* env, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar);
extern "C" jobject ripple_profile(JNIEnv* env, jlong handle);
extern "C" jint ripple_download(JNIEnv* env, jlong handle, jint peer, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data);
extern "C" void ripple_cancel_transfer(JNIEnv* env, jlong handle);
extern "C" jint ripple_poll(JNIEnv* env, jlong handle, jlong after);
extern "C" jint ripple_await_updates(JNIEnv* env, jlong handle, jlong after, jint timeout_ms);
extern "C" void ripple_wake(JNIEnv* env, jlong handle);
extern "C" jint ripple_logout(JNIEnv* env, jlong handle);
extern "C" jint ripple_user_id(JNIEnv* env, jlong handle);
extern "C" jbyteArray ripple_token(JNIEnv* env, jlong handle, jboolean refresh);
extern "C" jboolean ripple_take_group_change(JNIEnv* env, jlong handle);
extern "C" void ripple_close(JNIEnv* env, jlong handle);

FXN_RIPPLE_CLIENT(jboolean, nativeTakeInboxChange, jlong handle) {
  return ripple_take_inbox_change(env, handle);
}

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
) {
  return ripple_dialogs(env, handle, room, revision, draft, mask, flags, hidden_through, output);
}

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
) {
  return ripple_direct(env, handle, method, peer, operation, text, cursor, ids, everyone, around, after, output);
}

FXN_RIPPLE_CLIENT(jint, nativeOpen, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device) {
  return ripple_open(env, connection, ip, port, pem_ca, id_device);
}

FXN_RIPPLE_CLIENT(jboolean, nativeValidEmail, jbyteArray address) {
  return ripple_valid_email(env, address);
}

FXN_RIPPLE_CLIENT(jint, nativeContacts, jlong handle, jint method, jlong id, jbyteArray operation, jboolean accept, jobject output) {
  return ripple_contacts(env, handle, method, id, operation, accept, output);
}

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
) {
  return ripple_group(env, handle, method, id, operation, text, cursor, description, avatar, around, after, output);
}

FXN_RIPPLE_CLIENT(jint, nativeRequestCode, jlong handle, jbyteArray address, jbyteArray id_operation) {
  return ripple_request_code(env, handle, address, id_operation);
}

FXN_RIPPLE_CLIENT(jbyteArray, nativeChallengeId, jlong handle) {
  return ripple_challenge_id(env, handle);
}

FXN_RIPPLE_CLIENT(jlong, nativeResendAfterMs, jlong handle) {
  return ripple_resend_after_ms(env, handle);
}

FXN_RIPPLE_CLIENT(
  jint,
  nativeRegister,
  jlong handle,
  jbyteArray address,
  jbyteArray code,
  jbyteArray id_challenge,
  jbyteArray id_operation,
  jbyteArray password
) {
  return ripple_register(env, handle, address, code, id_challenge, id_operation, password);
}

FXN_RIPPLE_CLIENT(jint, nativePasswordLogin, jlong handle, jbyteArray address, jbyteArray password) {
  return ripple_password_login(env, handle, address, password);
}

FXN_RIPPLE_CLIENT(jint, nativeResume, jlong handle, jbyteArray token_access) {
  return ripple_resume(env, handle, token_access);
}

FXN_RIPPLE_CLIENT(jint, nativeRefresh, jlong handle, jbyteArray token_refresh, jbyteArray id_operation) {
  return ripple_refresh(env, handle, token_refresh, id_operation);
}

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
) {
  return ripple_send_media(env, handle, peer, id_message, data, type_mime, width, height, duration_ms);
}

FXN_RIPPLE_CLIENT(jboolean, nativeSupportsProfiles, jlong handle) {
  return ripple_supports_profiles(env, handle);
}

FXN_RIPPLE_CLIENT(jint, nativeFindUser, jlong handle, jint id_user) {
  return ripple_find_user(env, handle, id_user);
}

FXN_RIPPLE_CLIENT(jint, nativeUpdateProfile, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar) {
  return ripple_update_profile(env, handle, id_operation, nickname, avatar);
}

FXN_RIPPLE_CLIENT(jobject, nativeProfile, jlong handle) {
  return ripple_profile(env, handle);
}

FXN_RIPPLE_CLIENT(jint, nativeDownload, jlong handle, jint peer, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data) {
  return ripple_download(env, handle, peer, id_message, id_user, id_file, digest, data);
}

FXN_RIPPLE_CLIENT(void, nativeCancelTransfer, jlong handle) {
  ripple_cancel_transfer(env, handle);
}

FXN_RIPPLE_CLIENT(jint, nativePoll, jlong handle, jlong after) {
  return ripple_poll(env, handle, after);
}

FXN_RIPPLE_CLIENT(jint, nativeAwaitUpdates, jlong handle, jlong after, jint timeout_ms) {
  return ripple_await_updates(env, handle, after, timeout_ms);
}

FXN_RIPPLE_CLIENT(void, nativeWake, jlong handle) {
  ripple_wake(env, handle);
}

FXN_RIPPLE_CLIENT(jint, nativeLogout, jlong handle) {
  return ripple_logout(env, handle);
}

FXN_RIPPLE_CLIENT(jint, nativeUserId, jlong handle) {
  return ripple_user_id(env, handle);
}

FXN_RIPPLE_CLIENT(jbyteArray, nativeToken, jlong handle, jboolean refresh) {
  return ripple_token(env, handle, refresh);
}

FXN_RIPPLE_CLIENT(jboolean, nativeTakeGroupChange, jlong handle) {
  return ripple_take_group_change(env, handle);
}

FXN_RIPPLE_CLIENT(void, nativeClose, jlong handle) {
  ripple_close(env, handle);
}
