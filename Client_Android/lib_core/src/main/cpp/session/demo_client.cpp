#include "demo_client.h"

#include <limits>
#include <utility>

#include <openssl/crypto.h>
#include <openssl/rand.h>

namespace ripple {
namespace {

// Match the two public fixtures in Protocol/rust/src/demo.rs.
constexpr int kIdAlice = 1001;
constexpr int kIdBob = 1002;
constexpr auto kIdChat = (static_cast<std::int64_t>(kIdBob) << 32) | kIdAlice;
constexpr int kSizePage = 64;

constexpr const char* email(int id) {
  switch (id) {
    case kIdAlice:
      return "alice@example.test";
    case kIdBob:
      return "bob@example.test";
    default:
      return nullptr;
  }
}

bool valid_account(const v1::Account& account) {
  const auto address = email(account.profile().user_id());
  return nullptr != address && address == account.email();
}

bool new_id(std::string* id) {
  id->resize(16);
  const auto bytes = reinterpret_cast<unsigned char*>(id->data());
  if (1 != RAND_bytes(bytes, 16)) {
    return false;
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  return true;
}

bool valid_text(std::string_view text) {
  if (text.empty() || demo_client::kLimitTextBytes < text.size()) {
    return false;
  }
  // The demo accepts a single line. Protobuf already checks UTF-8 on decode.
  bool prefix = false;
  for (const unsigned char byte : text) {
    if (0x20 > byte || 0x7f == byte || (prefix && 0x80 <= byte && 0x9f >= byte)) {
      return false;
    }
    prefix = 0xc2 == byte;
  }
  return std::string_view::npos != text.find_first_not_of(' ');
}

bool valid_page(const v1::GetUpdatesResponse& page, std::int64_t after) {
  if (kSizePage < page.events_size() || (page.has_more() && 0 == page.events_size())) {
    return false;
  }
  auto cursor = after;
  for (const auto& event : page.events()) {
    const auto& message = event.message();
    // The disposable demo has one chat and only message events. This is not a general sync cursor.
    if (std::numeric_limits<std::int64_t>::max() == cursor || cursor + 1 != event.sync_seq() || event.sync_seq() != message.key().message_id() ||
        kIdChat != message.key().conversation_id() || 0 >= message.created_at() || nullptr == email(message.sender_id()) ||
        !valid_uuid(message.client_message_id())) {
      return false;
    }
    const auto& body = message.body();
    if (body.has_text()) {
      if (!valid_text(body.text().text()) || 0 != body.text().mentions_size()) {
        return false;
      }
    } else if (!media_transfer::valid(body)) {
      return false;
    }
    ++cursor;
  }
  return page.has_more() ? cursor < page.through_seq() : cursor == page.through_seq();
}

void clear_token(std::string& token) {
  OPENSSL_cleanse(token.data(), token.size());
  token.clear();
}

}

demo_client::demo_client() : media_(rpc_) {}

demo_client::~demo_client() {
  clear_token(token_access_);
  clear_token(token_refresh_);
}

rpc_result demo_client::open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device) {
  return rpc_.open(ip, port, pem_ca, id_device);
}

rpc_result demo_client::request_code(int id_user) {
  const auto address = email(id_user);
  if (nullptr == address || 0 != id_user_) {
    return rpc_result::kInvalid;
  }
  if (id_user_requested_ != id_user) {
    id_challenge_.clear();
  }
  v1::Request request;
  auto* input = request.mutable_send_email_code();
  if (!new_id(input->mutable_operation_id())) {
    return rpc_result::kIo;
  }
  input->set_email(address);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& received = response.send_email_code();
  if (!valid_uuid(received.challenge_id()) || 0 >= received.expires_at()) {
    return rpc_result::kProtocol;
  }
  id_challenge_ = received.challenge_id();
  id_user_requested_ = id_user;
  return rpc_result::kOk;
}

rpc_result demo_client::accept(const v1::Session& session, int id_user_expected) {
  const auto id_user = session.account().profile().user_id();
  if (!valid_account(session.account()) || (0 != id_user_expected && id_user_expected != id_user) || !valid_uuid(session.session_id()) ||
      kSizeTokenBytes != session.access_token().size() || kSizeTokenBytes != session.refresh_token().size()) {
    return rpc_result::kProtocol;
  }
  auto token_access = session.access_token();
  auto token_refresh = session.refresh_token();
  clear_token(token_access_);
  clear_token(token_refresh_);
  token_access_ = std::move(token_access);
  token_refresh_ = std::move(token_refresh);
  id_user_ = id_user;
  id_challenge_.clear();
  return rpc_result::kOk;
}

rpc_result demo_client::login(std::string_view code) {
  if (id_challenge_.empty() || 6 != code.size() || std::string_view::npos != code.find_first_not_of("0123456789")) {
    return rpc_result::kInvalidCode;
  }
  v1::Request request;
  auto* input = request.mutable_login();
  if (!new_id(input->mutable_operation_id())) {
    return rpc_result::kIo;
  }
  input->set_challenge_id(id_challenge_);
  input->set_code(code.data(), code.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept(response.login().session(), id_user_requested_) : result;
}

rpc_result demo_client::resume(std::string_view token_access) {
  if (kSizeTokenBytes != token_access.size() || 0 != id_user_) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  request.mutable_resume_session()->set_access_token(token_access.data(), token_access.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& resumed = response.resume_session();
  if (!valid_account(resumed.account()) || !valid_uuid(resumed.session_id())) {
    return rpc_result::kProtocol;
  }
  id_user_ = resumed.account().profile().user_id();
  id_challenge_.clear();
  return rpc_result::kOk;
}

rpc_result demo_client::refresh(std::string_view token_refresh, std::string_view id_operation) {
  if (kSizeTokenBytes != token_refresh.size() || !valid_uuid(id_operation)) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_refresh_session();
  input->set_operation_id(id_operation.data(), id_operation.size());
  input->set_refresh_token(token_refresh.data(), token_refresh.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept(response.refresh_session().session(), id_user_) : result;
}

rpc_result demo_client::send(std::string_view id_message, std::string_view text) {
  if (0 == id_user_ || !valid_uuid(id_message) || !valid_text(text)) {
    return rpc_result::kInvalid;
  }
  v1::MessageBody body;
  body.mutable_text()->set_text(text.data(), text.size());
  return publish(id_message, body);
}

rpc_result demo_client::send_media(
  std::string_view id_message,
  std::string_view data,
  std::string_view type_mime,
  int width,
  int height,
  std::int64_t duration_ms
) {
  if (0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::MessageBody body;
  const auto result = media_.upload(id_message, data, type_mime, width, height, duration_ms, body);
  if (rpc_result::kOk != result) {
    return result;
  }
  return media_.cancelled() ? rpc_result::kUnavailable : publish(id_message, body);
}

rpc_result demo_client::publish(std::string_view id_message, v1::MessageBody& body) {
  v1::Request request;
  auto* input = request.mutable_send_message();
  input->set_conversation_id(kIdChat);
  input->set_client_message_id(id_message.data(), id_message.size());
  input->mutable_body()->Swap(&body);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& sent = response.send_message();
  if (kIdChat != sent.key().conversation_id() || 0 >= sent.key().message_id() || 0 >= sent.created_at()) {
    return rpc_result::kProtocol;
  }
  return rpc_result::kOk;
}

rpc_result demo_client::download(std::int64_t id_message, std::string_view id_file, std::string_view digest, int size, std::string& data) {
  if (0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::MessageKey key;
  key.set_conversation_id(kIdChat);
  key.set_message_id(id_message);
  return media_.download(key, id_file, digest, size, data);
}

void demo_client::cancel_transfer() {
  media_.cancel();
}

rpc_result demo_client::poll(std::int64_t after) {
  page_.Clear();
  if (0 > after || 0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_get_updates();
  input->set_after_seq(after);
  input->set_limit(kSizePage);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  if (!valid_page(response.get_updates(), after)) {
    return rpc_result::kProtocol;
  }
  page_.Swap(response.mutable_get_updates());
  return rpc_result::kOk;
}

rpc_result demo_client::await_updates(std::int64_t after, int timeout_ms) {
  page_.Clear();
  if (0 > after || 0 > timeout_ms || 0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::SyncEvent event;
  bool synchronize = false;
  const auto result = rpc_.await_event(after, timeout_ms, event, synchronize);
  if (rpc_result::kOk != result) {
    return result;
  }
  if (synchronize) {
    return poll(after);
  }
  if (event.has_message()) {
    page_.set_through_seq(event.sync_seq());
    page_.add_events()->Swap(&event);
    if (!valid_page(page_, after)) {
      page_.Clear();
      return rpc_result::kProtocol;
    }
  }
  return rpc_result::kOk;
}

void demo_client::wake() const {
  rpc_.wake();
}

rpc_result demo_client::logout() {
  v1::Request request;
  request.mutable_logout();
  v1::Response response;
  return rpc_.call(request, response);
}

int demo_client::id_user() const {
  return id_user_;
}

std::string_view demo_client::token(bool refresh) const {
  return refresh ? token_refresh_ : token_access_;
}

const v1::GetUpdatesResponse& demo_client::page() const {
  return page_;
}

}
