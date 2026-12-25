#include "codec_test.h"

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <cstring>

#include <algorithm>
#include <string>
#include <string_view>

#include "session/chat_sync.h"
#include "session/group_rpc.h"
#include "transport/codec.h"

namespace ripple::test {
namespace {

using namespace std::string_view_literals;
using result = codec::result;

// Shared with Docs/Protocol.md and Protocol/rust/tests/framing.rs.
constexpr auto kPing = "\x00\x00\x00\x08\x08\x01\x10\x01\x18\x04\x6a\x00"sv;

void require(bool condition, const char* reason) {
  if (!condition) {
    std::fprintf(stderr, "Codec check failed: %s\n", reason);
    std::exit(EXIT_FAILURE);
  }
}

result receive(codec& stream, std::string_view& bytes, v1::Frame& frame) {
  while (!bytes.empty()) {
    const auto [buffer, capacity] = stream.input();
    require(nullptr != buffer && 0 < capacity, "missing input buffer");
    const auto count = std::min(bytes.size(), static_cast<std::size_t>(capacity));
    std::memcpy(buffer, bytes.data(), count);
    bytes.remove_prefix(count);
    const auto status = stream.decode(static_cast<int>(count), frame);
    if (result::kIncomplete != status) {
      return status;
    }
  }
  return result::kIncomplete;
}

v1::Frame ping() {
  v1::Frame frame;
  frame.set_version(codec::kVersionProtocol);
  frame.set_request_id(1);
  frame.set_type(v1::PACKET_TYPE_PING);
  frame.mutable_ping();
  return frame;
}

void check_chat_sync() {
  using namespace chat_sync;
  using login_identity::kIdAlice;
  using login_identity::kIdBob;
  v1::GetUpdatesResponse page;
  auto* item = page.add_events();
  item->set_sync_seq(11);
  auto* message = item->mutable_message();
  message->mutable_key()->set_conversation_id(kIdChat);
  message->mutable_key()->set_message_id(7);
  message->set_created_at(1);
  message->set_sender_id(kIdAlice);
  page.set_through_seq(14);
  page.set_has_more(true);
  require(valid_metadata(page, 10, kIdBob, false), "legacy cursor");
  require(!valid_metadata(page, 10, kIdBob, true), "unprojected current message");
  auto* initial = message->mutable_my_receipt();
  *initial->mutable_key() = message->key();
  initial->set_user_id(kIdBob);
  page.set_through_seq(11);
  require(valid_metadata(page, 10, kIdBob, true), "new page boundary");
  require(!valid_metadata(page, 10, kIdAlice, true), "another viewer's projection");
  require(!valid_metadata(page, 9, kIdBob, true), "sequence gap");
  auto* changed = page.add_events();
  changed->set_sync_seq(12);
  auto* receipt = changed->mutable_receipt()->mutable_receipt();
  *receipt = *initial;
  receipt->set_delivered_at(1);
  receipt->set_read_at(2);
  auto* redacted = page.add_events();
  redacted->set_sync_seq(13);
  redacted->mutable_suppressed();
  auto* removed = page.add_events();
  removed->set_sync_seq(14);
  auto* deleted = removed->mutable_deleted();
  deleted->set_conversation_id(kIdChat);
  deleted->add_message_ids(7);
  page.set_through_seq(14);
  page.set_has_more(false);
  require(valid_metadata(page, 10, kIdBob, true), "mixed sync page");
  require(!valid_metadata(page, 10, kIdBob, false), "legacy client cannot consume tombstones");
  require(!valid_metadata(page, 10, 10000, true), "account without the demo chat");
  receipt->set_delivered_at(3);
  require(!valid_metadata(page, 10, kIdBob, true), "read before delivery");
  receipt->set_delivered_at(1);
  v1::ReportReadResponse read;
  *read.add_receipts() = *receipt;
  require(valid_read_reply(read, {7}, kIdBob), "read confirmation");
  require(!valid_read_reply(read, {7}, kIdAlice) && !valid_read_reply(read, {8}, kIdBob), "foreign read confirmation");
  message->clear_my_receipt();
  message->mutable_author_summary()->set_recipients(1);
  auto* summary = changed->mutable_receipt()->mutable_author_summary();
  summary->set_recipients(1);
  summary->set_delivered(1);
  summary->set_read(1);
  require(valid_metadata(page, 10, kIdAlice, true), "author read receipt");
  deleted->add_message_ids(7);
  require(!valid_metadata(page, 10, kIdAlice, true), "duplicate deleted IDs");
  require(!valid_ids({}) && !valid_ids({0}) && !valid_ids({-1}) && !valid_ids({7, 7}), "invalid command ID sets");
  v1::DeleteMessagesResponse response;
  response.add_deleted_message_ids(7);
  response.add_deleted_message_ids(8);
  require(valid_delete_reply(response, {8, 7}), "unordered delete reply");
  require(!valid_delete_reply(response, {7, 9}), "foreign delete reply");
  require(!valid_delete_reply(response, {7}), "extra deleted ID");
}

void check_stream() {
  codec stream;
  const auto request = ping();
  require(kPing == stream.encode(request), "published Ping vector");
  v1::Frame frame;
  frame.set_request_id(72);
  for (std::size_t index = 0; index < kPing.size(); ++index) {
    auto byte = kPing.substr(index, 1);
    const auto status = receive(stream, byte, frame);
    if (index + 1 < kPing.size()) {
      require(result::kIncomplete == status && stream.partial() && 72 == frame.request_id(), "partial read published a frame");
      require(!stream.set_limit(4), "limit changed mid-frame");
      // Waking a local sender must leave the incoming prefix or body intact.
      require(kPing == stream.encode(request), "outbound frame during a partial read");
    } else {
      require(result::kComplete == status && !stream.partial() && frame.has_ping() && 1 == frame.request_id(), "bytewise Ping");
    }
  }

  // The first Ping has a different field order and an unknown optional field.
  std::string joined("\x00\x00\x00\x0a\x6a\x00\x18\x04\x10\x02\x08\x01\x28\x04"sv);
  joined.append(kPing);
  std::string_view bytes(joined);
  require(result::kComplete == receive(stream, bytes, frame) && 2 == frame.request_id() && kPing == bytes, "first coalesced frame");
  require(result::kComplete == receive(stream, bytes, frame) && 1 == frame.request_id() && bytes.empty(), "second coalesced frame");
}

void check_limits() {
  codec stream;
  v1::Frame frame;
  require(!stream.set_limit(0) && !stream.set_limit(codec::kLimitFrameBytes + 1), "unsafe negotiated limit");
  auto large = ping();
  large.set_type(v1::PACKET_TYPE_REQUEST);
  large.set_method(v1::METHOD_UPLOAD_CHUNK);
  auto* data = large.mutable_request()->mutable_upload_chunk()->mutable_data();
  data->resize(codec::kLimitFrameBytes, 'a');
  require(stream.encode(large).empty(), "oversized request");
  // Trim just the envelope overhead to exercise the inclusive upper bound in both directions.
  const auto overhead = large.ByteSizeLong() - data->size();
  data->resize(codec::kLimitFrameBytes - overhead);
  const auto encoded = stream.encode(large);
  std::string_view bytes(encoded);
  require(codec::kLimitFrameBytes + 4 == bytes.size() && "\x00\x10\x00\x00"sv == bytes.substr(0, 4), "1 MiB body prefix");
  require(result::kComplete == receive(stream, bytes, frame) && frame.request().upload_chunk().data() == *data, "1 MiB body");

  require(stream.set_limit(8) && kPing == stream.encode(ping()), "exact negotiated limit");
  bytes = kPing;
  require(result::kComplete == receive(stream, bytes, frame), "exact negotiated inbound limit");
  require(!stream.set_limit(9) && stream.set_limit(7) && stream.encode(ping()).empty(), "raising or exceeding negotiated limit");
  bytes = kPing;
  require(result::kInvalid == receive(stream, bytes, frame) && 8 == bytes.size(), "oversized prefix consumed a body");
}

void reject(std::string_view bytes) {
  codec stream;
  v1::Frame frame;
  frame.set_request_id(23);
  require(result::kInvalid == receive(stream, bytes, frame) && 23 == frame.request_id(), "malformed frame accepted or published");
  require(nullptr == stream.input().first && stream.encode(ping()).empty(), "malformed connection reused");
}

void check_group_rpc() {
  constexpr int kViewer = 1001;
  constexpr int kRoom = 100001;
  std::string key(16, 'x');
  key[6] = 0x40;
  key[8] = static_cast<char>(0x80);
  v1::Request request;
  require(group_rpc::prepare(request, v1::METHOD_LIST_GROUPS, 0, {}, {}, {}), "group list");
  require(request.list_groups().watch_changes(), "group watch opt-in");
  require(!group_rpc::prepare(request, v1::METHOD_JOIN_GROUP, 0, key, {}, {}), "zero group ID");
  require(!group_rpc::prepare(request, v1::METHOD_CREATE_GROUP, 0, key, " ", {}), "blank group name");
  require(group_rpc::prepare(request, v1::METHOD_CREATE_GROUP, 0, key, "Test", {}), "group create");
  require(v1::JOIN_POLICY_OPEN == request.create_group().join_policy(), "open groups only");
  require(group_rpc::prepare(request, v1::METHOD_CREATE_GROUP, 0, key, "Test", {}, "Two\nlines", "jpeg"), "group profile");
  require("jpeg" == request.create_group().avatar_jpeg() && "Two\nlines" == request.create_group().description(), "group fields");
  require(!group_rpc::prepare(request, v1::METHOD_CREATE_GROUP, 0, key, "Test", {}, std::string(257, 'x')), "description scalar limit");
  require(!group_rpc::prepare(request, v1::METHOD_CREATE_GROUP, 0, key, "Test", {}, "a\u202eb"), "group direction control");
  require(!group_rpc::prepare(request, v1::METHOD_JOIN_GROUP, kRoom, key, {}, {}, "extra"), "no metadata on join");
  require(group_rpc::prepare(request, v1::METHOD_GET_GROUP, kRoom, {}, {}, {}) && request.get_group().include_avatar(), "avatar request");
  require(group_rpc::prepare(request, v1::METHOD_SEND_MESSAGE, kRoom, key, "line\n🌊", {}), "multiline group send");
  require(request.send_message().client_message_id() == key && kRoom == request.send_message().conversation_id(), "group key");
  require(group_rpc::prepare(request, v1::METHOD_GET_HISTORY, kRoom, {}, {}, "test"), "group history");
  require("test" == request.get_history().pagination().page().cursor(), "opaque cursor");
  v1::Response reply;
  auto* batch = reply.mutable_get_history();
  auto* message = batch->add_messages();
  message->mutable_key()->set_message_id(9);
  message->mutable_key()->set_conversation_id(kRoom);
  message->set_sender_id(kViewer);
  message->set_client_message_id(key);
  message->set_created_at(1);
  message->mutable_body()->mutable_text()->set_text("test");
  require(group_rpc::valid(reply, kRoom, kViewer), "authorized group batch");
  require(!group_rpc::valid(reply, kRoom + 1, kViewer), "cross-group batch");
  batch->mutable_page()->set_has_more(true);
  require(!group_rpc::valid(reply, kRoom, kViewer), "missing history cursor");
  batch->mutable_page()->set_next_cursor("test");
  *batch->add_messages() = *message;
  require(!group_rpc::valid(reply, kRoom, kViewer), "duplicate group key");
}

void check_email_auth() {
  codec stream;
  v1::Frame frame;
  frame.set_version(codec::kVersionProtocol);
  frame.set_request_id(1);
  frame.set_type(v1::PACKET_TYPE_REQUEST);
  frame.set_method(v1::METHOD_REGISTRATION_CODE);
  frame.mutable_request()->mutable_registration_code();
  require(!stream.encode(frame).empty(), "registration code request");
  frame.set_method(v1::METHOD_SEND_EMAIL_CODE);
  require(stream.encode(frame).empty(), "registration and demo code requests must remain distinct");
  frame.set_method(v1::METHOD_REGISTER);
  frame.mutable_request()->mutable_register_();
  require(!stream.encode(frame).empty(), "registration request");
  frame.set_method(v1::METHOD_PASSWORD_LOGIN);
  require(stream.encode(frame).empty(), "registration cannot serve as login");
  frame.mutable_request()->mutable_password_login();
  require(!stream.encode(frame).empty(), "password login request");

  frame.set_type(v1::PACKET_TYPE_RESPONSE);
  frame.mutable_response()->mutable_password_login();
  require(!stream.encode(frame).empty(), "password login response");
  frame.set_method(v1::METHOD_REGISTER);
  require(stream.encode(frame).empty(), "registration must not return a login response");
  frame.mutable_response()->mutable_register_();
  require(!stream.encode(frame).empty(), "empty registration response");
  frame.set_method(v1::METHOD_REGISTRATION_CODE);
  frame.mutable_response()->mutable_registration_code();
  require(!stream.encode(frame).empty(), "registration code response");
}

void check_envelopes() {
  reject("\x00\x00\x00\x00"sv);
  reject("\x00\x10\x00\x01"sv);
  reject("\xff\xff\xff\xff"sv);
  reject("\x00\x00\x00\x01\x08"sv);
  reject("\x00\x00\x00\x08\x08\x02\x10\x01\x18\x04\x6a\x00"sv);
  reject("\x00\x00\x00\x08\x08\x01\x10\x01\x18\x05\x6a\x00"sv);
  reject("\x00\x00\x00\x08\x08\x01\x10\x00\x18\x04\x6a\x00"sv);

  codec stream;
  v1::Frame frame;
  auto future = "\x00\x00\x00\x0e\x08\x01\x10\x08\x18\x01\x20\x86\x01\x52\x03\xb2\x08\x00"sv;
  require(result::kComplete == receive(stream, future, frame) && 134 == frame.method(), "unknown request method");
  frame.set_method(v1::METHOD_HELLO);
  require(stream.encode(frame).empty(), "known request without the corresponding payload");
  frame.set_type(v1::PACKET_TYPE_RESPONSE);
  frame.mutable_response()->mutable_login();
  require(stream.encode(frame).empty(), "response method mismatch");
  frame.mutable_response()->mutable_hello();
  require(!stream.encode(frame).empty(), "typed response");
  auto* error = frame.mutable_response()->mutable_error();
  require(stream.encode(frame).empty(), "unspecified error");
  error->set_code(v1::ERROR_CODE_UNAVAILABLE);
  require(!stream.encode(frame).empty(), "error response");
  frame.set_type(v1::PACKET_TYPE_EVENT);
  frame.set_method(v1::METHOD_UNSPECIFIED);
  frame.mutable_event()->mutable_sync();
  require(stream.encode(frame).empty(), "event with request ID");
  frame.set_request_id(0);
  require(!stream.encode(frame).empty(), "event without request ID");
  frame.mutable_event()->mutable_group_list_changed();
  require(!stream.encode(frame).empty(), "group notice without sync position");
}

}

void check_codec() {
  check_stream();
  check_limits();
  check_envelopes();
  check_email_auth();
  check_chat_sync();
  check_group_rpc();
}

}

int main() {
  ripple::test::check_codec();
  return EXIT_SUCCESS;
}
