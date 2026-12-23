#pragma once

#include <cstdint>
#include <string_view>

namespace ripple {

constexpr int kMaxPemBytes = 64 * 1024;

enum class probe_result {
  kOk = 0,
  kInvalid = 1,
  kIo = 2,
  kTimeout = 3,
  kTls = 4,
  kProtocol = 5
};

probe_result probe(std::string_view ip, std::uint16_t port, std::string_view ca_pem, std::string_view device_id);

}
