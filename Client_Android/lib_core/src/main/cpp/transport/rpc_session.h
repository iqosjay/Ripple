#pragma once

#include <cstdint>

#include <deque>
#include <string>
#include <string_view>

#include "connection.h"
#include "pb/frame.pb.h"

namespace ripple {

bool valid_uuid(std::string_view value);

// One outstanding request per connection. Live events can precede an RPC response.
class rpc_session {
 public:
  ~rpc_session();
  rpc_result open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device);
  rpc_result call(v1::Request& request, v1::Response& response);
  rpc_result await_event(std::int64_t after, int timeout_ms, v1::SyncEvent& event, bool& synchronize);
  void wake() const;

 private:
  static constexpr std::uint32_t kLimitFrameBytes = 1024 * 1024;  // Cap allocations before decoding untrusted frames.

  rpc_result exchange(const v1::Frame& request, v1::Frame& response);
  rpc_result receive(v1::Frame& frame, connection::deadline until, bool* interrupted);
  bool enqueue(v1::Frame& frame);

  connection connection_;                   // Single worker, except for wake().
  std::uint64_t id_request_ = 0;            // Includes Hello and Ping.
  std::uint32_t limit_ = kLimitFrameBytes;  // Hello may only lower the local cap.
  bool ready_ = false;                      // Send close_notify only for a usable connection.
  bool authenticated_ = false;              // A probe must never receive a push.
  std::deque<v1::SyncEvent> events_;        // Queue pushes while waiting for a matching RPC reply.
  bool overflow_ = false;                   // Repair dropped pushes using the committed cursor.

  std::uint32_t header_ = 0;               // Network byte order until all four bytes arrive.
  std::string body_;                       // Empty while receiving the header.
  int offset_ = 0;                         // Preserve a split header or body across a local wake.
  connection::deadline deadline_frame_{};  // A partial frame cannot extend its own deadline.
};

}
