#pragma once

#include <cstdint>

#include <deque>
#include <string_view>

#include "codec.h"
#include "connection.h"
#include "uuid.h"

namespace ripple {

// One outstanding request per connection. Live events can precede an RPC response.
class rpc_session {
 public:
  ~rpc_session();
  rpc_result open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device);
  rpc_result call(v1::Request& request, v1::Response& response);
  bool supports_message_events() const;
  bool supports_profiles() const;
  bool take_group_change();
  bool take_inbox_change();
  rpc_result await_event(std::int64_t after, int timeout_ms, v1::SyncEvent& event, bool& synchronize);
  void wake() const;

 private:
  rpc_result exchange(const v1::Frame& request, v1::Frame& response);
  rpc_result receive(v1::Frame& frame, connection::deadline until, bool* interrupted);
  bool enqueue(v1::Frame& frame);

  connection connection_;                  // Single worker, except for wake().
  codec codec_;                            // An interrupted push belongs to this connection only.
  connection::deadline deadline_frame_{};  // A partial frame cannot extend its own deadline.
  std::uint64_t id_request_ = 0;           // Includes Hello and Ping.
  bool ready_ = false;                     // Send close_notify only for a usable connection.
  bool authenticated_ = false;             // A probe must never receive a push.
  bool message_events_ = false;            // Never downgrade an unsend to a local deletion.
  bool profiles_ = false;                  // Legacy servers cannot authorize avatar downloads.
  bool group_profiles_ = false;            // Require explicit support before sending a description or photo.
  bool inbox_changed_ = false;             // Wake the authenticated contacts and private chat owner.
  bool groups_changed_ = false;            // Coalesce hints separately from the private sync cursor.
  std::deque<v1::SyncEvent> events_;       // Queue pushes while waiting for a matching RPC reply.
  bool overflow_ = false;                  // Repair dropped pushes using the committed cursor.
};

}
