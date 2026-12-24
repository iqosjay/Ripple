#include "rpc_session.h"

#include <cstddef>
#include <cstring>

#include <algorithm>
#include <chrono>
#include <string>

#include <arpa/inet.h>

namespace ripple {
namespace {

constexpr std::uint32_t kVersionProtocol = 1;
constexpr auto kTimeoutRpc = std::chrono::seconds(15);

rpc_result classify(const v1::Error& error) {
  switch (error.code()) {
    case v1::ERROR_CODE_INVALID_ARGUMENT:
    case v1::ERROR_CODE_IDEMPOTENCY_MISMATCH:
    case v1::ERROR_CODE_CHUNK_OFFSET:
    case v1::ERROR_CODE_DIGEST_MISMATCH:
    case v1::ERROR_CODE_FILE_TOO_LARGE:
      return rpc_result::kInvalid;
    case v1::ERROR_CODE_INVALID_CODE:
      return rpc_result::kInvalidCode;
    case v1::ERROR_CODE_RATE_LIMITED:
      return rpc_result::kRateLimited;
    case v1::ERROR_CODE_UNAUTHENTICATED:
    case v1::ERROR_CODE_SESSION_REPLACED:
      return error.retryable() ? rpc_result::kUnavailable : rpc_result::kRejected;
    case v1::ERROR_CODE_UNSUPPORTED_METHOD:
      return rpc_result::kUnsupported;
    case v1::ERROR_CODE_UNSPECIFIED:
    case v1::ERROR_CODE_PROTOCOL:
    case v1::ERROR_CODE_UNSUPPORTED_VERSION:
      return rpc_result::kProtocol;
    default:
      // A permission failure or a future error code is not evidence of an expired session.
      return rpc_result::kUnavailable;
  }
}

}

rpc_result rpc_session::receive(v1::Frame& frame, connection::deadline until, bool* interrupted) {
  for (;;) {
    const bool header = body_.empty();
    const bool started = !header || 0 != offset_;
    const auto size = header ? static_cast<int>(sizeof(header_)) : static_cast<int>(body_.size());
    auto* buffer = header ? reinterpret_cast<char*>(&header_) : body_.data();
    // The idle deadline covers the first byte only. An RPC deadline covers the full exchange.
    auto deadline = until;
    if (started) {
      deadline = nullptr == interrupted ? std::min(until, deadline_frame_) : deadline_frame_;
    }
    int received = 0;
    const auto result = connection_.read_some(buffer + offset_, size - offset_, deadline, nullptr != interrupted, received);
    if (rpc_result::kOk != result) {
      return result;
    }
    if (0 == received && nullptr != interrupted) {
      *interrupted = true;
      return rpc_result::kOk;
    }
    if (!started) {
      deadline_frame_ = connection::clock::now() + kTimeoutRpc;
    }
    offset_ += received;
    if (size != offset_) {
      continue;
    }
    offset_ = 0;
    if (header) {
      const auto length = ntohl(header_);
      if (0 == length || limit_ < length) {
        return rpc_result::kProtocol;
      }
      body_.resize(length);
      continue;
    }
    if (!frame.ParseFromString(body_) || kVersionProtocol != frame.version()) {
      return rpc_result::kProtocol;
    }
    body_.clear();
    return rpc_result::kOk;
  }
}

bool rpc_session::enqueue(v1::Frame& frame) {
  constexpr std::size_t kLimitEvents = 64;
  constexpr std::size_t kLimitQueueBytes = 1024 * 1024;
  if (!authenticated_ || v1::PACKET_TYPE_EVENT != frame.type() || 0 != frame.request_id() || v1::METHOD_UNSPECIFIED != frame.method() ||
      !frame.event().sync().has_message() || 0 >= frame.event().sync().sync_seq()) {
    return false;
  }
  // Bound queued data even if the peer sends a burst of oversized messages during an RPC.
  if (kLimitEvents <= events_.size() || kLimitQueueBytes / kLimitEvents < frame.ByteSizeLong()) {
    events_.clear();
    overflow_ = true;
    return true;
  }
  events_.emplace_back().Swap(frame.mutable_event()->mutable_sync());
  return true;
}

rpc_result rpc_session::exchange(const v1::Frame& request, v1::Frame& response) {
  const auto until = connection::clock::now() + kTimeoutRpc;
  const auto size = request.ByteSizeLong();
  if (0 == size || limit_ < size) {
    return rpc_result::kProtocol;
  }
  const auto header = htonl(static_cast<std::uint32_t>(size));
  std::string buffer(sizeof(header) + size, '\0');
  std::memcpy(buffer.data(), &header, sizeof(header));
  if (!request.SerializeToArray(buffer.data() + sizeof(header), static_cast<int>(size))) {
    return rpc_result::kProtocol;
  }
  const auto sent = connection_.write_all(buffer.data(), static_cast<int>(buffer.size()), until);
  if (rpc_result::kOk != sent) {
    return sent;
  }
  for (;;) {
    const auto result = receive(response, until, nullptr);
    if (rpc_result::kOk != result) {
      return result;
    }
    if (v1::PACKET_TYPE_EVENT == response.type()) {
      if (!enqueue(response)) {
        return rpc_result::kProtocol;
      }
      continue;
    }
    if (request.request_id() != response.request_id() || request.method() != response.method()) {
      return rpc_result::kProtocol;
    }
    return rpc_result::kOk;
  }
}

void rpc_session::wake() const {
  connection_.wake();
}

rpc_result rpc_session::await_event(std::int64_t after, int timeout_ms, v1::SyncEvent& event, bool& synchronize) {
  if (!ready_ || !authenticated_) {
    return rpc_result::kIo;
  }
  const auto until = connection::clock::now() + std::chrono::milliseconds(timeout_ms);
  for (;;) {
    if (connection_.take_wake()) {
      return rpc_result::kOk;
    }
    if (overflow_) {
      overflow_ = false;
      synchronize = true;
      return rpc_result::kOk;
    }
    while (!events_.empty()) {
      if (after < events_.front().sync_seq()) {
        event.Swap(&events_.front());
        events_.pop_front();
        synchronize = after + 1 != event.sync_seq();
        return rpc_result::kOk;
      }
      events_.pop_front();
    }
    v1::Frame frame;
    bool interrupted = false;
    const auto result = receive(frame, until, &interrupted);
    if (rpc_result::kTimeout == result && body_.empty() && 0 == offset_) {
      synchronize = true;
      return rpc_result::kOk;
    }
    if (rpc_result::kOk != result || interrupted) {
      return result;
    }
    if (!enqueue(frame)) {
      return rpc_result::kProtocol;
    }
  }
}

bool valid_uuid(std::string_view value) {
  return 16 == value.size() && 0x40 == (value[6] & 0xf0) && 0x80 == (value[8] & 0xc0);
}

rpc_session::~rpc_session() {
  if (ready_) {
    connection_.finish();
  }
}

rpc_result rpc_session::open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device) {
  if (!valid_uuid(id_device)) {
    return rpc_result::kInvalid;
  }
  const auto connected = connection_.open(ip, port, pem_ca);
  if (rpc_result::kOk != connected) {
    return connected;
  }

  v1::Request request;
  auto* hello = request.mutable_hello();
  hello->add_supported_versions(kVersionProtocol);
  hello->set_client_version("0.1.1");
  auto* device = hello->mutable_device();
  device->set_device_id(id_device.data(), id_device.size());
  device->set_platform(v1::PLATFORM_ANDROID);
  v1::Response response;
  ready_ = true;
  const auto negotiated = call(request, response);
  if (rpc_result::kOk != negotiated) {
    return negotiated;
  }
  const auto& settings = response.hello();
  if (kVersionProtocol != settings.selected_version() || 0 >= settings.server_time() || 0 == settings.heartbeat_interval_ms() ||
      0 == settings.max_frame_bytes() || kLimitFrameBytes < settings.max_frame_bytes()) {
    return rpc_result::kProtocol;
  }
  limit_ = settings.max_frame_bytes();

  v1::Frame ping;
  ping.set_version(kVersionProtocol);
  ping.set_request_id(++id_request_);
  ping.set_type(v1::PACKET_TYPE_PING);
  ping.mutable_ping();
  v1::Frame pong;
  ready_ = false;
  const auto heartbeat = exchange(ping, pong);
  if (rpc_result::kOk != heartbeat) {
    return heartbeat;
  }
  if (v1::PACKET_TYPE_PONG != pong.type() || !pong.has_pong() || 0 >= pong.pong().server_time()) {
    return rpc_result::kProtocol;
  }
  ready_ = true;
  return rpc_result::kOk;
}

rpc_result rpc_session::call(v1::Request& request, v1::Response& response) {
  if (!ready_) {
    return rpc_result::kIo;
  }
  ready_ = false;
  v1::Frame outgoing;
  outgoing.set_version(kVersionProtocol);
  outgoing.set_request_id(++id_request_);
  outgoing.set_type(v1::PACKET_TYPE_REQUEST);
  // The v1 contract assigns the same number to the method and both success payload tags.
  outgoing.set_method(static_cast<v1::Method>(request.payload_case()));
  outgoing.mutable_request()->Swap(&request);
  v1::Frame incoming;
  const auto status = exchange(outgoing, incoming);
  if (rpc_result::kOk != status) {
    return status;
  }
  if (v1::PACKET_TYPE_RESPONSE != incoming.type() || !incoming.has_response()) {
    return rpc_result::kProtocol;
  }
  if (incoming.response().has_error()) {
    const auto result = classify(incoming.response().error());
    // Upload recovery needs to distinguish a stale offset from a rejected attachment.
    response.Swap(incoming.mutable_response());
    ready_ = rpc_result::kProtocol != result;
    return result;
  }
  if (static_cast<int>(incoming.response().payload_case()) != static_cast<int>(outgoing.method())) {
    return rpc_result::kProtocol;
  }
  response.Swap(incoming.mutable_response());
  if (response.has_login() || response.has_resume_session() || response.has_refresh_session()) {
    authenticated_ = true;
  } else if (response.has_logout()) {
    authenticated_ = false;
  }
  ready_ = true;
  return rpc_result::kOk;
}

}
