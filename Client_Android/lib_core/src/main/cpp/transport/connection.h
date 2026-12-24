#pragma once

#include <cstdint>

#include <memory>
#include <string_view>

#include <netinet/in.h>

#include <openssl/ssl.h>

#include "channel.h"

namespace ripple {

// A single-use TLS connection. Only wake() may run concurrently with the network worker.
class connection {
 public:
  using clock = event_looper::clock;
  using deadline = event_looper::deadline;

  connection() : channel_(looper_), tls_(nullptr, SSL_free) {}
  connection(const connection&) = delete;
  connection& operator=(const connection&) = delete;

  rpc_result open(std::string_view ip, std::uint16_t port, std::string_view pem_ca);
  rpc_result read_some(char* data, int count, deadline until, bool interruptible, int& received);
  rpc_result write_all(const void* data, int count, deadline until);
  void wake() const;
  bool take_wake() const;
  void finish();

 private:
  rpc_result prepare(const in_addr& address, std::string_view pem_ca);
  rpc_result wait_tls(int result, deadline until, rpc_result failure, bool interruptible = false);

  event_looper looper_;                            // Release the looper last, after the socket is closed.
  channel channel_;                                // Release the socket only after SSL_free.
  std::unique_ptr<SSL, decltype(&SSL_free)> tls_;  // Retain the private trust store only for this connection.
};

}
