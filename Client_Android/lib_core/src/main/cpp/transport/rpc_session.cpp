#include "rpc_session.h"

#include <cstddef>

#include <algorithm>
#include <chrono>

#include <openssl/crypto.h>

namespace ripple {
namespace {

constexpr auto kTimeoutRpc = std::chrono::seconds(15);

rpc_result classify(const v1::Error& error, const v1::Request& request) {
  // These commands can fail permanently for one resource without revoking the session.
  if (!error.retryable() && (request.has_delete_messages() || request.has_report_read() || request.has_find_user() ||
                             request.has_update_profile() || request.download_chunk().has_user_id() || request.has_get_history() ||
                             request.has_list_members() || request.has_join_group() || request.has_leave_group() || request.has_set_mute() ||
                             request.has_dissolve_group() || request.has_get_group() || request.has_send_message() ||
                             request.has_request_contact() || request.has_decide_contact())) {
    if (v1::ERROR_CODE_NOT_FOUND == error.code() || v1::ERROR_CODE_GROUP_DISSOLVED == error.code()) {
      return rpc_result::kNotFound;
    }
    if (v1::ERROR_CODE_PERMISSION_DENIED == error.code() || v1::ERROR_CODE_NOT_MEMBER == error.code()) {
      return rpc_result::kPermissionDenied;
    }
  }
  switch (error.code()) {
    case v1::ERROR_CODE_ALREADY_DECIDED:
    case v1::ERROR_CODE_CONFLICT:
    case v1::ERROR_CODE_CURSOR_EXPIRED:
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
    const bool started = codec_.partial();
    // The idle deadline covers the first byte only. An RPC deadline covers the full exchange.
    auto deadline = until;
    if (started) {
      deadline = nullptr == interrupted ? std::min(until, deadline_frame_) : deadline_frame_;
    }
    const auto [buffer, size] = codec_.input();
    if (nullptr == buffer) {
      return rpc_result::kProtocol;
    }
    int received = 0;
    const auto result = connection_.read_some(buffer, size, deadline, nullptr != interrupted, received);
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
    switch (codec_.decode(received, frame)) {
      case codec::result::kIncomplete:
        continue;
      case codec::result::kComplete:
        return rpc_result::kOk;
      case codec::result::kInvalid:
        return rpc_result::kProtocol;
    }
  }
}

bool rpc_session::enqueue(v1::Frame& frame) {
  if (authenticated_ && v1::PACKET_TYPE_EVENT == frame.type() && frame.event().has_inbox_changed()) {
    inbox_changed_ = true;
    return true;
  }
  if (authenticated_ && v1::PACKET_TYPE_EVENT == frame.type() && frame.event().has_group_list_changed()) {
    groups_changed_ = true;
    return true;
  }
  constexpr std::size_t kLimitEvents = 64;
  constexpr std::size_t kLimitQueueBytes = 1024 * 1024;
  const auto& event = frame.event().sync();
  if (!authenticated_ || v1::PACKET_TYPE_EVENT != frame.type() || v1::SyncEvent::UPDATE_NOT_SET == event.update_case() || 0 >= event.sync_seq()) {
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
  auto buffer = codec_.encode(request);
  if (buffer.empty()) {
    return rpc_result::kProtocol;
  }
  const auto sent = connection_.write_all(buffer.data(), static_cast<int>(buffer.size()), until);
  if (request.request().has_register_() || request.request().has_password_login()) {
    OPENSSL_cleanse(buffer.data(), buffer.size());
  }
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
    if (connection_.take_wake() || groups_changed_ || inbox_changed_) {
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
    if (rpc_result::kTimeout == result && !codec_.partial()) {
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
  hello->add_supported_versions(codec::kVersionProtocol);
  hello->set_client_version("0.1.1");
  hello->set_supports_message_events(true);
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
  message_events_ = settings.supports_message_events();
  profiles_ = settings.supports_profiles();
  group_profiles_ = settings.supports_group_profiles();
  if (codec::kVersionProtocol != settings.selected_version() || 0 >= settings.server_time() || 0 == settings.heartbeat_interval_ms() ||
      !codec_.set_limit(settings.max_frame_bytes())) {
    return rpc_result::kProtocol;
  }

  v1::Frame ping;
  ping.set_version(codec::kVersionProtocol);
  ping.set_request_id(++id_request_);
  ping.set_type(v1::PACKET_TYPE_PING);
  ping.mutable_ping();
  v1::Frame pong;
  ready_ = false;
  const auto heartbeat = exchange(ping, pong);
  if (rpc_result::kOk != heartbeat) {
    return heartbeat;
  }
  if (v1::PACKET_TYPE_PONG != pong.type() || 0 >= pong.pong().server_time()) {
    return rpc_result::kProtocol;
  }
  ready_ = true;
  return rpc_result::kOk;
}

bool rpc_session::take_inbox_change() {
  const bool pending = inbox_changed_;
  inbox_changed_ = false;
  return pending;
}

bool rpc_session::take_group_change() {
  const bool pending = groups_changed_;
  groups_changed_ = false;
  return pending;
}

bool rpc_session::supports_message_events() const {
  return message_events_;
}

bool rpc_session::supports_profiles() const {
  return profiles_;
}

rpc_result rpc_session::call(v1::Request& request, v1::Response& response) {
  if (!ready_) {
    return rpc_result::kIo;
  }
  if (!group_profiles_ && request.has_create_group() && (!request.create_group().description().empty() || !request.create_group().avatar_jpeg().empty())) {
    return rpc_result::kUnsupported;
  }
  ready_ = false;
  v1::Frame outgoing;
  outgoing.set_version(codec::kVersionProtocol);
  outgoing.set_request_id(++id_request_);
  outgoing.set_type(v1::PACKET_TYPE_REQUEST);
  // The v1 contract assigns the same number to the method and both success payload tags.
  outgoing.set_method(static_cast<v1::Method>(request.payload_case()));
  outgoing.mutable_request()->Swap(&request);
  v1::Frame incoming;
  const auto status = exchange(outgoing, incoming);
  auto* payload = outgoing.mutable_request();
  if (payload->has_register_() || payload->has_password_login()) {
    auto* password = payload->has_register_() ? payload->mutable_register_()->mutable_password() : payload->mutable_password_login()->mutable_password();
    OPENSSL_cleanse(password->data(), password->size());
  }
  if (rpc_result::kOk != status) {
    return status;
  }
  if (v1::PACKET_TYPE_RESPONSE != incoming.type()) {
    return rpc_result::kProtocol;
  }
  if (incoming.response().has_error()) {
    const auto result = classify(incoming.response().error(), outgoing.request());
    // Upload recovery needs to distinguish a stale offset from a rejected attachment.
    response.Swap(incoming.mutable_response());
    ready_ = rpc_result::kProtocol != result;
    return result;
  }
  response.Swap(incoming.mutable_response());
  if (response.has_login() || response.has_password_login() || response.has_resume_session() || response.has_refresh_session()) {
    authenticated_ = true;
  } else if (response.has_logout()) {
    authenticated_ = false;
  }
  ready_ = true;
  return rpc_result::kOk;
}

}
