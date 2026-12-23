#pragma once

#include <chrono>
#include <cstdint>
#include <memory>
#include <string_view>

#include <netinet/in.h>
#include <openssl/ssl.h>

#include "probe.h"

namespace ripple {

// Single-use, single-worker stream. Deadlines apply to entire operations, including short transfers.
class tls_stream {
 public:
  using clock = std::chrono::steady_clock;
  using deadline = clock::time_point;

  tls_stream() = default;
  ~tls_stream();
  tls_stream(const tls_stream&) = delete;
  tls_stream& operator=(const tls_stream&) = delete;

  probe_result open(std::string_view ip, std::uint16_t port, std::string_view ca_pem);
  probe_result read_exact(void* data, int count, deadline until);
  probe_result write_all(const void* data, int count, deadline until);
  void finish();

 private:
  probe_result prepare(const in_addr& address, std::string_view ca_pem);
  probe_result connect_socket(const sockaddr_in& endpoint, deadline until);
  probe_result wait_for(std::uint32_t interest, deadline until);
  probe_result wait_tls(int result, deadline until, probe_result failure);
  template<typename Byte, typename Operation>
  probe_result transfer(Byte* cursor, int count, deadline until, Operation operation);

  int socket_ = -1;                                                   // Own the descriptor independently of the SSL socket BIO.
  int epoll_ = -1;                                                    // A probe never shares events with another connection.
  std::unique_ptr<SSL, decltype(&SSL_free)> tls_{nullptr, SSL_free};  // Retain the private trust store only for this connection.
};

}
