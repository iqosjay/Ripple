#pragma once

#include <cstdint>

#include <chrono>

#include "rpc_result.h"

namespace ripple {

// One worker waits on one network descriptor and a separate cross-thread signal.
class event_looper {
 public:
  using clock = std::chrono::steady_clock;
  using deadline = clock::time_point;

  event_looper() = default;
  ~event_looper();
  event_looper(const event_looper&) = delete;
  event_looper& operator=(const event_looper&) = delete;

  rpc_result watch(int descriptor, std::uint32_t interests);
  rpc_result wait(std::uint32_t interest, deadline until, bool interruptible = false);
  void wake() const;
  bool take_wake() const;

 private:
  bool add(int descriptor, std::uint32_t interests);

  int descriptor_epoll_ = -1;  // The channel owns the monitored socket.
  int descriptor_wake_ = -1;   // Retain a wake sent before the next idle wait.
};

}
