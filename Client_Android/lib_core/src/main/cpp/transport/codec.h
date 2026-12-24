#pragma once

#include <cstdint>

#include <array>
#include <string>
#include <utility>

#include "pb/frame.pb.h"

namespace ripple {

// One TLS byte stream owns one decoder. Encoding a request never disturbs a partially received push.
class codec {
 public:
  static constexpr std::uint32_t kVersionProtocol = 1;            // The frame and Hello must agree.
  static constexpr std::uint32_t kLimitFrameBytes = 1024 * 1024;  // Excludes the four-byte prefix.

  enum class result {
    kIncomplete,
    kComplete,
    kInvalid
  };

  bool set_limit(std::uint32_t bytes);
  std::string encode(const v1::Frame& frame) const;

  // Read at most the returned count into the pointer, then pass the actual positive count to decode().
  std::pair<char*, int> input();
  result decode(int received, v1::Frame& frame);
  bool partial() const;

 private:
  std::uint32_t limit_ = kLimitFrameBytes;  // Hello can lower the cap only between frames.
  std::array<unsigned char, 4> header_{};   // Keep the wire order until all four bytes arrive.
  std::string body_;                        // Allocate only after validating the length.
  int offset_ = 0;                          // Preserve either partial read across local wakes.
  bool failed_ = false;                     // Never try to resynchronize a malformed stream.
};

}
