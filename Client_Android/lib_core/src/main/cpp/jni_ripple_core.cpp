#include "jni_ripple_core.h"

#include <array>
#include <string_view>

#include <openssl/crypto.h>

#include "debug_password.h"

extern "C" jint ripple_probe(JNIEnv* env, jstring ip, jint port, jbyteArray pem_ca, jbyteArray id_device);

FXN_RIPPLE_CORE(jint, probe, jstring ip, jint port, jbyteArray pem_ca, jbyteArray id_device) {
  return ripple_probe(env, ip, port, pem_ca, id_device);
}

FXN_RIPPLE_CORE(jboolean, verifyDebugPassword, jbyteArray input) {
  if (nullptr == input) {
    return JNI_FALSE;
  }
  const auto length = env->GetArrayLength(input);
  if (ripple::kLengthDebugPassword != length) {
    return JNI_FALSE;
  }

  // Do not pin Java memory during the KDF. Wipe the copy even if the JNI read failed.
  std::array<char, ripple::kLengthDebugPassword> password{};
  env->GetByteArrayRegion(input, 0, length, reinterpret_cast<jbyte*>(password.data()));
  const bool verified = !env->ExceptionCheck() && ripple::verify_debug_password(std::string_view(password.data(), password.size()));
  OPENSSL_cleanse(password.data(), password.size());
  return verified ? JNI_TRUE : JNI_FALSE;
}
