#include "codec.h"

#include <cstddef>

namespace ripple {
namespace {

// The v1 method number is also the oneof tag of a request or a successful response.
bool valid_envelope(const v1::Frame& frame) {
  if (codec::kVersionProtocol != frame.version()) {
    return false;
  }
  const auto method = static_cast<int>(frame.method());
  const bool identified = 0 != frame.request_id();
  switch (frame.type()) {
    case v1::PACKET_TYPE_REQUEST: {
      if (!identified || 0 >= method || !frame.has_request()) {
        return false;
      }
      const auto tag = static_cast<int>(frame.request().payload_case());
      // Protobuf preserves an unknown oneof as unknown fields. Keep the method for error dispatch.
      return method == tag || (0 == tag && !v1::Method_IsValid(method));
    }
    case v1::PACKET_TYPE_RESPONSE:
      if (!identified || 0 >= method || !frame.has_response()) {
        return false;
      }
      if (frame.response().has_error()) {
        return 0 < frame.response().error().code();
      }
      return method == static_cast<int>(frame.response().payload_case());
    case v1::PACKET_TYPE_EVENT:
      return !identified && 0 == method && frame.has_event() && v1::Event::PAYLOAD_NOT_SET != frame.event().payload_case();
    case v1::PACKET_TYPE_PING:
      return identified && 0 == method && frame.has_ping();
    case v1::PACKET_TYPE_PONG:
      return identified && 0 == method && frame.has_pong();
    default:
      return false;
  }
}

}

bool codec::set_limit(std::uint32_t bytes) {
  if (failed_ || partial() || 0 == bytes || limit_ < bytes) {
    return false;
  }
  limit_ = bytes;
  return true;
}

std::string codec::encode(const v1::Frame& frame) const {
  if (failed_ || !valid_envelope(frame)) {
    return {};
  }
  const auto size = frame.ByteSizeLong();
  if (0 == size || limit_ < size) {
    return {};
  }
  std::string buffer(header_.size() + size, '\0');
  const auto prefix = reinterpret_cast<unsigned char*>(buffer.data());
  for (std::size_t index = 0; index < header_.size(); ++index) {
    prefix[header_.size() - 1 - index] = static_cast<unsigned char>(size >> (8 * index));
  }
  if (!frame.SerializeToArray(buffer.data() + header_.size(), static_cast<int>(size))) {
    return {};
  }
  return buffer;
}

std::pair<char*, int> codec::input() {
  if (failed_) {
    return {};
  }
  // Never consume bytes from the next frame, even if OpenSSL has already decrypted it.
  auto* data = body_.empty() ? reinterpret_cast<char*>(header_.data()) : body_.data();
  const auto size = static_cast<int>(body_.empty() ? header_.size() : body_.size());
  return std::make_pair(data + offset_, size - offset_);
}

codec::result codec::decode(int received, v1::Frame& frame) {
  const int remaining = input().second;
  if (0 >= received || remaining < received) {
    failed_ = true;
    return result::kInvalid;
  }
  if (remaining != received) {
    offset_ += received;
    return result::kIncomplete;
  }
  offset_ = 0;
  if (body_.empty()) {
    std::uint32_t length = 0;
    for (const auto byte : header_) {
      length = (length << 8) | byte;
    }
    if (0 == length || limit_ < length) {
      failed_ = true;
      return result::kInvalid;
    }
    body_.resize(length);
    return result::kIncomplete;
  }
  v1::Frame decoded;
  if (!decoded.ParseFromString(body_) || !valid_envelope(decoded)) {
    failed_ = true;
    return result::kInvalid;
  }
  frame.Swap(&decoded);
  body_.clear();
  return result::kComplete;
}

bool codec::partial() const {
  return !body_.empty() || 0 != offset_;
}

}
