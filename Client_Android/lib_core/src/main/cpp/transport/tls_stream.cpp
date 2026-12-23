#include "tls_stream.h"

#include <cerrno>
#include <string>

#include <arpa/inet.h>
#include <openssl/err.h>
#include <openssl/pem.h>
#include <openssl/x509v3.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <unistd.h>

namespace ripple {
namespace {

constexpr auto kConnectTimeout = std::chrono::seconds(10);
constexpr char kCipher[] = "TLS_AES_256_GCM_SHA384";

bool load_ca(SSL_CTX* context, std::string_view pem) {
  constexpr std::string_view kBegin = "-----BEGIN CERTIFICATE-----";
  constexpr std::string_view kEnd = "-----END CERTIFICATE-----";
  constexpr std::string_view kWhitespace = " \r\n\t";
  const auto start = pem.find_first_not_of(kWhitespace);
  if (std::string_view::npos == start || kMaxPemBytes < pem.size() || std::string_view::npos != pem.find('\0')) {
    return false;
  }
  pem.remove_prefix(start);
  const auto end = pem.find(kEnd);
  if (0 != pem.find(kBegin) || std::string_view::npos != pem.find(kBegin, kBegin.size()) || std::string_view::npos == end ||
      std::string_view::npos != pem.find_first_not_of(kWhitespace, end + kEnd.size())) {
    return false;
  }

  const std::unique_ptr<BIO, decltype(&BIO_free)> input(BIO_new_mem_buf(pem.data(), static_cast<int>(pem.size())), BIO_free);
  if (!input) {
    return false;
  }
  // Reject password prompts on untrusted input. Only a public CA certificate belongs here.
  const auto reject_password = [](char*, int, int, void*) -> int {
    return 0;
  };
  const std::unique_ptr<X509, decltype(&X509_free)> ca(PEM_read_bio_X509(input.get(), nullptr, reject_password, nullptr), X509_free);
  return ca && 0 < X509_check_ca(ca.get()) && 1 == X509_STORE_add_cert(SSL_CTX_get_cert_store(context), ca.get());
}

}

tls_stream::~tls_stream() {
  tls_.reset();
  if (0 <= socket_) {
    close(socket_);
  }
  if (0 <= epoll_) {
    close(epoll_);
  }
}

probe_result tls_stream::prepare(const in_addr& address, std::string_view ca_pem) {
  const std::unique_ptr<SSL_CTX, decltype(&SSL_CTX_free)> context(SSL_CTX_new(TLS_client_method()), SSL_CTX_free);
  if (!context || 1 != SSL_CTX_set_min_proto_version(context.get(), TLS1_3_VERSION) || 1 != SSL_CTX_set_max_proto_version(context.get(), TLS1_3_VERSION) ||
      1 != SSL_CTX_set_ciphersuites(context.get(), kCipher)) {
    return probe_result::kTls;
  }
  if (!load_ca(context.get(), ca_pem)) {
    return probe_result::kInvalid;
  }
  SSL_CTX_set_verify(context.get(), SSL_VERIFY_PEER, nullptr);
  SSL_CTX_set_mode(context.get(), SSL_MODE_ENABLE_PARTIAL_WRITE);
  tls_.reset(SSL_new(context.get()));
  // Verify the actual destination's four address bytes against the IP SAN, never a DNS name or CN.
  const auto bytes = reinterpret_cast<const unsigned char*>(&address.s_addr);
  if (!tls_ || 1 != X509_VERIFY_PARAM_set1_ip(SSL_get0_param(tls_.get()), bytes, sizeof(address.s_addr))) {
    return probe_result::kTls;
  }
  return probe_result::kOk;
}

probe_result tls_stream::wait_for(std::uint32_t interest, deadline until) {
  for (;;) {
    const auto remaining = std::chrono::ceil<std::chrono::milliseconds>(until - clock::now()).count();
    if (0 >= remaining) {
      return probe_result::kTimeout;
    }
    epoll_event ready{};
    const auto count = epoll_wait(epoll_, &ready, 1, static_cast<int>(remaining));
    if (0 > count && EINTR == errno) {
      continue;
    }
    if (0 > count) {
      return probe_result::kIo;
    }
    if (0 == count) {
      return probe_result::kTimeout;
    }
    // Let SO_ERROR or TLS consume the final state, including data coalesced with a close.
    if (0 != (ready.events & (interest | EPOLLERR | EPOLLHUP | EPOLLRDHUP))) {
      return probe_result::kOk;
    }
  }
}

probe_result tls_stream::connect_socket(const sockaddr_in& endpoint, deadline until) {
  socket_ = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
  epoll_ = epoll_create1(EPOLL_CLOEXEC);
  if (0 > socket_ || 0 > epoll_) {
    return probe_result::kIo;
  }
  const int result = connect(socket_, reinterpret_cast<const sockaddr*>(&endpoint), sizeof(endpoint));
  if (0 != result && EINPROGRESS != errno && EINTR != errno) {
    return probe_result::kIo;
  }
  epoll_event registration{};
  registration.events = EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET;
  registration.data.fd = socket_;
  if (0 != epoll_ctl(epoll_, EPOLL_CTL_ADD, socket_, &registration)) {
    return probe_result::kIo;
  }
  if (0 != result) {
    const auto status = wait_for(EPOLLOUT, until);
    if (probe_result::kOk != status) {
      return status;
    }
    int error = 0;
    socklen_t length = sizeof(error);
    if (0 != getsockopt(socket_, SOL_SOCKET, SO_ERROR, &error, &length) || 0 != error) {
      return probe_result::kIo;
    }
  }
  return probe_result::kOk;
}

probe_result tls_stream::wait_tls(int result, deadline until, probe_result failure) {
  // A TLS read can require a socket write, and a TLS write can require a socket read.
  switch (SSL_get_error(tls_.get(), result)) {
    case SSL_ERROR_WANT_READ:
      return wait_for(EPOLLIN, until);
    case SSL_ERROR_WANT_WRITE:
      return wait_for(EPOLLOUT, until);
    case SSL_ERROR_SYSCALL:
      return EINTR == errno ? probe_result::kOk : probe_result::kIo;
    default:
      return failure;
  }
}

probe_result tls_stream::open(std::string_view ip, std::uint16_t port, std::string_view ca_pem) {
  sockaddr_in endpoint{};
  endpoint.sin_family = AF_INET;
  endpoint.sin_port = htons(port);
  if (0 == port || INET_ADDRSTRLEN <= ip.size() || std::string_view::npos != ip.find('\0') ||
      1 != inet_pton(AF_INET, std::string(ip).c_str(), &endpoint.sin_addr)) {
    return probe_result::kInvalid;
  }
  const auto first_octet = ntohl(endpoint.sin_addr.s_addr) >> 24;
  if (0 == first_octet || 224 <= first_octet) {
    return probe_result::kInvalid;
  }
  const auto prepared = prepare(endpoint.sin_addr, ca_pem);
  if (probe_result::kOk != prepared) {
    return prepared;
  }

  const auto until = clock::now() + kConnectTimeout;
  const auto connected = connect_socket(endpoint, until);
  if (probe_result::kOk != connected) {
    return connected;
  }
  if (1 != SSL_set_fd(tls_.get(), socket_)) {
    return probe_result::kTls;
  }
  for (;;) {
    if (until <= clock::now()) {
      return probe_result::kTimeout;
    }
    ERR_clear_error();
    const int result = SSL_connect(tls_.get());
    if (1 == result) {
      break;
    }
    const auto status = wait_tls(result, until, probe_result::kTls);
    if (probe_result::kOk != status) {
      return status;
    }
  }
  if (nullptr == SSL_get0_peer_certificate(tls_.get()) || X509_V_OK != SSL_get_verify_result(tls_.get()) ||
      TLS1_3_VERSION != SSL_version(tls_.get()) || kCipher != std::string_view(SSL_get_cipher_name(tls_.get()))) {
    return probe_result::kTls;
  }
  return probe_result::kOk;
}

template<typename Byte, typename Operation>
probe_result tls_stream::transfer(Byte* cursor, int count, deadline until, Operation operation) {
  while (0 < count) {
    if (until <= clock::now()) {
      return probe_result::kTimeout;
    }
    // Drain buffered data before waiting for an edge. On WANT_READ or WANT_WRITE retry with the exact same pointer and count.
    ERR_clear_error();
    const int result = operation(tls_.get(), cursor, count);
    if (0 < result) {
      cursor += result;
      count -= result;
      continue;
    }
    const auto status = wait_tls(result, until, probe_result::kIo);
    if (probe_result::kOk != status) {
      return status;
    }
  }
  return probe_result::kOk;
}

probe_result tls_stream::read_exact(void* data, int count, deadline until) {
  return transfer(static_cast<char*>(data), count, until, SSL_read);
}

probe_result tls_stream::write_all(const void* data, int count, deadline until) {
  return transfer(static_cast<const char*>(data), count, until, SSL_write);
}

void tls_stream::finish() {
  // Best effort on this nonblocking socket. Do not wait for the peer's close_notify.
  SSL_shutdown(tls_.get());
}

}
