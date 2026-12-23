#include "ripple_core.h"

#include <array>
#include <cstdint>
#include <string>
#include <string_view>

#include "transport/probe.h"

FXN_RIPPLE_CORE(jint, probe, jstring ip, jint port, jbyteArray ca_pem, jbyteArray device_id) {
  using ripple::probe_result;
  constexpr auto kInvalid = static_cast<jint>(probe_result::kInvalid);
  if (nullptr == ip || nullptr == ca_pem || nullptr == device_id || 1 > port || 65535 < port) {
    return kInvalid;
  }
  const auto length_ip = env->GetStringLength(ip);
  const auto length_pem = env->GetArrayLength(ca_pem);
  if (7 > length_ip || 15 < length_ip || 0 >= length_pem || ripple::kMaxPemBytes < length_pem || 16 != env->GetArrayLength(device_id)) {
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
    env->GetByteArrayRegion(ca_pem, 0, length_pem, reinterpret_cast<jbyte*>(pem.data()));
    if (env->ExceptionCheck()) {
      return kInvalid;
    }
    std::array<jbyte, 16> id{};
    env->GetByteArrayRegion(device_id, 0, 16, id.data());
    if (env->ExceptionCheck()) {
      return kInvalid;
    }
    const std::string_view bytes(reinterpret_cast<const char*>(id.data()), id.size());
    return static_cast<jint>(ripple::probe(address.data(), static_cast<std::uint16_t>(port), pem, bytes));
  } catch (...) {
    // C++ exceptions must never cross a JNI boundary.
    return static_cast<jint>(probe_result::kIo);
  }
}
