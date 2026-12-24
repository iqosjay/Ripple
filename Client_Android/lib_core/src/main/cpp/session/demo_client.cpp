#include "demo_client.h"

#include <limits>
#include <utility>

#include <openssl/crypto.h>
#include <openssl/rand.h>

#include "login_identity.h"
#include "message_text.h"

namespace ripple {
namespace {

using login_identity::demo_email;
using login_identity::kIdAlice;
using login_identity::kIdBob;
constexpr auto kIdChat = (static_cast<std::int64_t>(kIdBob) << 32) | kIdAlice;
constexpr int kSizeBatch = 64;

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

bool valid_batch(const v1::GetUpdatesResponse& batch, std::int64_t after, int id_user) {
  // Only the fixture accounts can access this conversation. New accounts have no contacts yet.
  if ((demo_email(id_user).empty() && 0 != batch.events_size()) || kSizeBatch < batch.events_size() || (batch.has_more() && 0 == batch.events_size())) {
    return false;
  }
  auto cursor = after;
  for (const auto& event : batch.events()) {
    const auto& message = event.message();
    // The disposable demo has one chat and only message events. This is not a general sync cursor.
    if (std::numeric_limits<std::int64_t>::max() == cursor || cursor + 1 != event.sync_seq() || event.sync_seq() != message.key().message_id() ||
        kIdChat != message.key().conversation_id() || 0 >= message.created_at() || demo_email(message.sender_id()).empty() ||
        !valid_uuid(message.client_message_id())) {
      return false;
    }
    const auto& body = message.body();
    if (body.has_text()) {
      if (!message_text::valid(body.text().text()) || 0 != body.text().mentions_size()) {
        return false;
      }
    } else if (!media_transfer::valid(body)) {
      return false;
    }
    ++cursor;
  }
  return batch.has_more() ? cursor < batch.through_seq() : cursor == batch.through_seq();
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

rpc_result demo_client::request_code(int id_demo, std::string_view address, std::string_view id_operation) {
  resend_ms_ = 0;
  if (0 != id_demo) {
    address = demo_email(id_demo);
  } else if (!login_identity::valid_recipient(address) || !valid_uuid(id_operation)) {
    return rpc_result::kInvalid;
  }
  if (address.empty() || 0 != id_user_) {
    return rpc_result::kInvalid;
  }
  if (id_demo_ != id_demo) {
    id_challenge_.clear();
  }
  v1::Request request;
  auto* input = request.mutable_send_email_code();
  if (0 == id_demo) {
    input->set_operation_id(id_operation.data(), id_operation.size());
  } else if (!new_id(input->mutable_operation_id())) {
    return rpc_result::kIo;
  }
  input->set_email(address.data(), address.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    resend_ms_ = response.error().retry_after_ms();
    return result;
  }
  const auto& received = response.send_email_code();
  if (!valid_uuid(received.challenge_id()) || 0 >= received.expires_at()) {
    return rpc_result::kProtocol;
  }
  id_challenge_ = received.challenge_id();
  id_demo_ = id_demo;
  resend_ms_ = received.resend_after_ms();
  return rpc_result::kOk;
}

std::string_view demo_client::id_challenge() const {
  return id_challenge_;
}

std::uint32_t demo_client::resend_after_ms() const {
  return resend_ms_;
}

rpc_result demo_client::accept(const v1::Session& session, std::string_view expected) {
  const auto id_user = session.account().profile().user_id();
  if (!login_identity::valid_account(id_user, session.account().email(), expected) || (0 != id_user_ && id_user_ != id_user) ||
      !valid_uuid(session.session_id()) || kSizeTokenBytes != session.access_token().size() || kSizeTokenBytes != session.refresh_token().size()) {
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
  id_demo_ = 0;
  return rpc_result::kOk;
}

rpc_result demo_client::login(std::string_view code, std::string_view address, std::string_view id_challenge, std::string_view id_operation) {
  if (0 != id_user_ || 6 != code.size() || std::string_view::npos != code.find_first_not_of("0123456789")) {
    return rpc_result::kInvalidCode;
  }
  v1::Request request;
  auto* input = request.mutable_login();
  if (0 != id_demo_) {
    if (id_challenge_.empty() || !address.empty()) {
      return rpc_result::kInvalidCode;
    }
    address = demo_email(id_demo_);
    id_challenge = id_challenge_;
    if (!new_id(input->mutable_operation_id())) {
      return rpc_result::kIo;
    }
  } else {
    if (!login_identity::valid_recipient(address) || !valid_uuid(id_challenge) || !valid_uuid(id_operation)) {
      return rpc_result::kInvalidCode;
    }
    input->set_operation_id(id_operation.data(), id_operation.size());
  }
  input->set_challenge_id(id_challenge.data(), id_challenge.size());
  input->set_code(code.data(), code.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept(response.login().session(), address) : result;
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
  if (!login_identity::valid_account(resumed.account().profile().user_id(), resumed.account().email(), {}) || !valid_uuid(resumed.session_id())) {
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
  return rpc_result::kOk == result ? accept(response.refresh_session().session(), {}) : result;
}

rpc_result demo_client::send(std::string_view id_message, std::string_view text) {
  if (demo_email(id_user_).empty() || !valid_uuid(id_message) || !message_text::valid(text)) {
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
  if (demo_email(id_user_).empty()) {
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
  if (demo_email(id_user_).empty()) {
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
  batch_.Clear();
  if (0 > after || 0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_get_updates();
  input->set_after_seq(after);
  input->set_limit(kSizeBatch);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  if (!valid_batch(response.get_updates(), after, id_user_)) {
    return rpc_result::kProtocol;
  }
  batch_.Swap(response.mutable_get_updates());
  return rpc_result::kOk;
}

rpc_result demo_client::await_updates(std::int64_t after, int timeout_ms) {
  batch_.Clear();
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
    batch_.set_through_seq(event.sync_seq());
    batch_.add_events()->Swap(&event);
    if (!valid_batch(batch_, after, id_user_)) {
      batch_.Clear();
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

const v1::GetUpdatesResponse& demo_client::batch() const {
  return batch_;
}

}
