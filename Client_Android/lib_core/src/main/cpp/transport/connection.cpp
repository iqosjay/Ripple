#include "connection.h"

#include <cerrno>

#include <chrono>
#include <string>

#include <arpa/inet.h>

#include <openssl/err.h>
#include <openssl/pem.h>
#include <openssl/x509v3.h>

namespace ripple {
namespace {

constexpr auto kTimeoutConnect = std::chrono::seconds(10);
constexpr char kCipher[] = "TLS_AES_256_GCM_SHA384";

bool load_ca(SSL_CTX* context, std::string_view pem) {
  constexpr std::string_view kBegin = "-----BEGIN CERTIFICATE-----";
  constexpr std::string_view kEnd = "-----END CERTIFICATE-----";
  constexpr std::string_view kWhitespace = " \r\n\t";
  const auto start = pem.find_first_not_of(kWhitespace);
  if (std::string_view::npos == start || kLimitPemBytes < pem.size() || std::string_view::npos != pem.find('\0')) {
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
  constexpr auto kRejectPassword = [](char*, int, int, void*) -> int {
    return 0;
  };
  const std::unique_ptr<X509, decltype(&X509_free)> ca(PEM_read_bio_X509(input.get(), nullptr, kRejectPassword, nullptr), X509_free);
  return ca && 0 < X509_check_ca(ca.get()) && 1 == X509_STORE_add_cert(SSL_CTX_get_cert_store(context), ca.get());
}

}

rpc_result connection::prepare(const in_addr& address, std::string_view pem_ca) {
  const std::unique_ptr<SSL_CTX, decltype(&SSL_CTX_free)> context(SSL_CTX_new(TLS_client_method()), SSL_CTX_free);
  if (!context || 1 != SSL_CTX_set_min_proto_version(context.get(), TLS1_3_VERSION) || 1 != SSL_CTX_set_max_proto_version(context.get(), TLS1_3_VERSION) ||
      1 != SSL_CTX_set_ciphersuites(context.get(), kCipher)) {
    return rpc_result::kTls;
  }
  if (!load_ca(context.get(), pem_ca)) {
    return rpc_result::kInvalid;
  }
  SSL_CTX_set_verify(context.get(), SSL_VERIFY_PEER, nullptr);
  SSL_CTX_set_mode(context.get(), SSL_MODE_ENABLE_PARTIAL_WRITE);
  tls_.reset(SSL_new(context.get()));
  // Verify the actual destination's four address bytes against the IP SAN, never a DNS name or CN.
  const auto bytes = reinterpret_cast<const unsigned char*>(&address.s_addr);
  if (!tls_ || 1 != X509_VERIFY_PARAM_set1_ip(SSL_get0_param(tls_.get()), bytes, sizeof(address.s_addr))) {
    return rpc_result::kTls;
  }
  return rpc_result::kOk;
}

void connection::wake() const {
  looper_.wake();
}

bool connection::take_wake() const {
  return looper_.take_wake();
}

rpc_result connection::wait_tls(int result, deadline until, rpc_result failure, bool interruptible) {
  // A TLS read can require a socket write, and a TLS write can require a socket read.
  switch (SSL_get_error(tls_.get(), result)) {
    case SSL_ERROR_WANT_READ:
      return channel_.wait_readable(until, interruptible);
    case SSL_ERROR_WANT_WRITE:
      return channel_.wait_writable(until);
    case SSL_ERROR_SYSCALL:
      return EINTR == errno ? rpc_result::kOk : rpc_result::kIo;
    default:
      return failure;
  }
}

rpc_result connection::open(std::string_view ip, std::uint16_t port, std::string_view pem_ca) {
  sockaddr_in endpoint{};
  endpoint.sin_family = AF_INET;
  endpoint.sin_port = htons(port);
  if (tls_ || 0 == port || INET_ADDRSTRLEN <= ip.size() || std::string_view::npos != ip.find('\0') ||
      1 != inet_pton(AF_INET, std::string(ip).c_str(), &endpoint.sin_addr)) {
    return rpc_result::kInvalid;
  }
  const auto octet_first = ntohl(endpoint.sin_addr.s_addr) >> 24;
  if (0 == octet_first || 224 <= octet_first) {
    return rpc_result::kInvalid;
  }
  const auto prepared = prepare(endpoint.sin_addr, pem_ca);
  if (rpc_result::kOk != prepared) {
    return prepared;
  }

  const auto until = clock::now() + kTimeoutConnect;
  const auto connected = channel_.connect_to(endpoint, until);
  if (rpc_result::kOk != connected) {
    return connected;
  }
  if (1 != SSL_set_fd(tls_.get(), channel_.descriptor())) {
    return rpc_result::kTls;
  }
  for (;;) {
    if (until <= clock::now()) {
      return rpc_result::kTimeout;
    }
    ERR_clear_error();
    const int result = SSL_connect(tls_.get());
    if (1 == result) {
      break;
    }
    const auto status = wait_tls(result, until, rpc_result::kTls);
    if (rpc_result::kOk != status) {
      return status;
    }
  }
  if (nullptr == SSL_get0_peer_certificate(tls_.get()) || X509_V_OK != SSL_get_verify_result(tls_.get()) ||
      TLS1_3_VERSION != SSL_version(tls_.get()) || kCipher != std::string_view(SSL_get_cipher_name(tls_.get()))) {
    return rpc_result::kTls;
  }
  return rpc_result::kOk;
}

rpc_result connection::read_some(char* data, int count, deadline until, bool interruptible, int& received) {
  received = 0;
  for (;;) {
    if (interruptible && take_wake()) {
      return rpc_result::kOk;
    }
    if (until <= clock::now()) {
      return rpc_result::kTimeout;
    }
    // Drain OpenSSL before waiting for a socket edge, even when SSL_pending reports zero.
    ERR_clear_error();
    const int result = SSL_read(tls_.get(), data, count);
    if (0 < result) {
      received = result;
      return rpc_result::kOk;
    }
    const auto status = wait_tls(result, until, rpc_result::kIo, interruptible);
    if (rpc_result::kOk != status) {
      return status;
    }
  }
}

rpc_result connection::write_all(const void* data, int count, deadline until) {
  auto cursor = static_cast<const char*>(data);
  while (0 < count) {
    if (until <= clock::now()) {
      return rpc_result::kTimeout;
    }
    // Drain buffered data before waiting for an edge. On WANT_READ or WANT_WRITE retry with the exact same pointer and count.
    ERR_clear_error();
    const int result = SSL_write(tls_.get(), cursor, count);
    if (0 < result) {
      cursor += result;
      count -= result;
      continue;
    }
    const auto status = wait_tls(result, until, rpc_result::kIo);
    if (rpc_result::kOk != status) {
      return status;
    }
  }
  return rpc_result::kOk;
}

void connection::finish() {
  // Best effort on this nonblocking socket. Do not wait for the peer's close_notify.
  SSL_shutdown(tls_.get());
}

}
