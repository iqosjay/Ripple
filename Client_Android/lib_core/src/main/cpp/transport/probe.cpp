#include "probe.h"

#include <chrono>
#include <cstring>
#include <string>

#include <arpa/inet.h>

#include "ripple/v1/frame.pb.h"
#include "tls_stream.h"

namespace ripple {
namespace {

constexpr std::uint32_t kVersion = 1;
constexpr std::uint32_t kMaxFrameBytes = 1024 * 1024;
constexpr auto kRpcTimeout = std::chrono::seconds(15);

probe_result exchange(tls_stream& stream, const v1::Frame& request, v1::Frame& response, std::uint32_t limit) {
  const auto until = tls_stream::clock::now() + kRpcTimeout;
  const auto size = request.ByteSizeLong();
  if (0 == size || limit < size) {
    return probe_result::kProtocol;
  }
  std::uint32_t header = htonl(static_cast<std::uint32_t>(size));
  std::string buffer(sizeof(header) + size, '\0');
  std::memcpy(buffer.data(), &header, sizeof(header));
  if (!request.SerializeToArray(buffer.data() + sizeof(header), static_cast<int>(size))) {
    return probe_result::kProtocol;
  }
  const auto sent = stream.write_all(buffer.data(), static_cast<int>(buffer.size()), until);
  if (probe_result::kOk != sent) {
    return sent;
  }
  const auto received = stream.read_exact(&header, sizeof(header), until);
  if (probe_result::kOk != received) {
    return received;
  }
  const auto length = ntohl(header);
  if (0 == length || limit < length) {
    return probe_result::kProtocol;
  }
  buffer.resize(length);
  const auto body = stream.read_exact(buffer.data(), static_cast<int>(length), until);
  if (probe_result::kOk != body) {
    return body;
  }
  if (!response.ParseFromString(buffer) || kVersion != response.version() || request.request_id() != response.request_id() ||
      request.method() != response.method()) {
    return probe_result::kProtocol;
  }
  return probe_result::kOk;
}

}

probe_result probe(std::string_view ip, std::uint16_t port, std::string_view ca_pem, std::string_view device_id) {
  if (16 != device_id.size() || 0x40 != (device_id[6] & 0xf0) || 0x80 != (device_id[8] & 0xc0)) {
    return probe_result::kInvalid;
  }
  tls_stream stream;
  const auto connected = stream.open(ip, port, ca_pem);
  if (probe_result::kOk != connected) {
    return connected;
  }

  // Probe connections have no credentials or subscriptions. No events may precede the replies.
  v1::Frame request;
  request.set_version(kVersion);
  request.set_request_id(1);
  request.set_type(v1::PACKET_TYPE_REQUEST);
  request.set_method(v1::METHOD_HELLO);
  auto* hello = request.mutable_request()->mutable_hello();
  hello->add_supported_versions(kVersion);
  hello->set_client_version("0.1.0");
  auto* device = hello->mutable_device();
  device->set_device_id(device_id.data(), device_id.size());
  device->set_platform(v1::PLATFORM_ANDROID);

  v1::Frame response;
  const auto negotiated = exchange(stream, request, response, kMaxFrameBytes);
  if (probe_result::kOk != negotiated) {
    return negotiated;
  }
  if (v1::PACKET_TYPE_RESPONSE != response.type() || !response.has_response() || !response.response().has_hello()) {
    return probe_result::kProtocol;
  }
  const auto& settings = response.response().hello();
  if (kVersion != settings.selected_version() || 0 >= settings.server_time() || 0 == settings.heartbeat_interval_ms() ||
      0 == settings.max_frame_bytes() || kMaxFrameBytes < settings.max_frame_bytes()) {
    return probe_result::kProtocol;
  }

  const auto limit = settings.max_frame_bytes();
  v1::Frame ping;
  ping.set_version(kVersion);
  ping.set_request_id(2);
  ping.set_type(v1::PACKET_TYPE_PING);
  ping.set_method(v1::METHOD_UNSPECIFIED);
  ping.mutable_ping();
  const auto heartbeat = exchange(stream, ping, response, limit);
  if (probe_result::kOk != heartbeat) {
    return heartbeat;
  }
  if (v1::PACKET_TYPE_PONG != response.type() || !response.has_pong() || 0 >= response.pong().server_time()) {
    return probe_result::kProtocol;
  }
  stream.finish();
  return probe_result::kOk;
}

}
