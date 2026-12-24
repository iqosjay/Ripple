#pragma once

#include <netinet/in.h>

#include "event_looper.h"

namespace ripple {

class channel {
 public:
  explicit channel(event_looper& looper);
  ~channel();
  channel(const channel&) = delete;
  channel& operator=(const channel&) = delete;

  rpc_result connect_to(const sockaddr_in& endpoint, event_looper::deadline until);
  rpc_result wait_readable(event_looper::deadline until, bool interruptible);
  rpc_result wait_writable(event_looper::deadline until);
  int descriptor() const;

 private:
  event_looper& looper_;  // The connection keeps the looper alive until the channel closes.
  int socket_ = -1;       // The TLS socket BIO borrows this descriptor.
};

}
