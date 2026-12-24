#include "jni_ripple_core.h"

#include <cstddef>
#include <cstdint>

#include <array>
#include <string>
#include <string_view>

#include <openssl/crypto.h>

#include "debug_password.h"
#include "transport/probe.h"

FXN_RIPPLE_CORE(jint, probe, jstring ip, jint port, jbyteArray pem_ca, jbyteArray id_device) {
  using ripple::rpc_result;
  constexpr auto kInvalid = static_cast<jint>(rpc_result::kInvalid);
  if (nullptr == ip || nullptr == pem_ca || nullptr == id_device || 1 > port || 65535 < port) {
    return kInvalid;
  }
  const auto length_ip = env->GetStringLength(ip);
  const auto length_pem = env->GetArrayLength(pem_ca);
  if (7 > length_ip || 15 < length_ip || 0 >= length_pem || ripple::kLimitPemBytes < length_pem || 16 != env->GetArrayLength(id_device)) {
    return kInvalid;
  }

  // Copy the small inputs before any network wait. No Java array stays pinned during I/O.
  try {
    std::array<char, 3 * 15 + 1> address{};
    env->GetStringUTFRegion(ip, 0, length_ip, address.data());
    if (env->ExceptionCheck()) {
      return kInvalid;
    }
    std::string pem(static_cast<std::size_t>(length_pem), '\0');
    env->GetByteArrayRegion(pem_ca, 0, length_pem, reinterpret_cast<jbyte*>(pem.data()));
    if (env->ExceptionCheck()) {
      return kInvalid;
    }
    std::array<jbyte, 16> id{};
    env->GetByteArrayRegion(id_device, 0, 16, id.data());
    if (env->ExceptionCheck()) {
      return kInvalid;
    }
    const std::string_view bytes(reinterpret_cast<const char*>(id.data()), id.size());
    return static_cast<jint>(ripple::probe(address.data(), static_cast<std::uint16_t>(port), pem, bytes));
  } catch (...) {
    // C++ exceptions must never cross a JNI boundary.
    return static_cast<jint>(rpc_result::kIo);
  }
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
