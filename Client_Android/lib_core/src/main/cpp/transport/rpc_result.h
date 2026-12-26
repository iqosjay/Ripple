#pragma once

namespace ripple {

constexpr int kLimitPemBytes = 64 * 1024;

// Keep these values in sync with RippleCore and RippleClient.
enum class rpc_result {
  kOk = 0,
  kInvalid = 1,
  kIo = 2,
  kTimeout = 3,
  kTls = 4,
  kProtocol = 5,
  kInvalidCode = 6,
  kRateLimited = 7,
  kRejected = 8,
  kUnsupported = 9,
  kUnavailable = 10,
  kNotFound = 11,
  kPermissionDenied = 12
};

}
