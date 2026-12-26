#include "ripple_client.h"

#include <utility>

#include <openssl/crypto.h>
#include "direct_rpc.h"
#include "login_identity.h"
#include "message_text.h"

namespace ripple {
namespace {

void clear_token(std::string& token) {
  OPENSSL_cleanse(token.data(), token.size());
  token.clear();
}

}

ripple_client::ripple_client() : media_(rpc_) {}

ripple_client::~ripple_client() {
  clear_token(token_access_);
  clear_token(token_refresh_);
}

rpc_result ripple_client::open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device) {
  return rpc_.open(ip, port, pem_ca, id_device);
}

rpc_result ripple_client::request_code(std::string_view address, std::string_view id_operation) {
  resend_ms_ = 0;
  if (!login_identity::valid_recipient(address) || !valid_uuid(id_operation)) {
    return rpc_result::kInvalid;
  }
  if (address.empty() || 0 != id_user_) {
    return rpc_result::kInvalid;
  }
  id_challenge_.clear();
  v1::Request request;
  auto* input = request.mutable_registration_code();
  input->set_operation_id(id_operation.data(), id_operation.size());
  input->set_email(address.data(), address.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    resend_ms_ = response.error().retry_after_ms();
    return result;
  }
  const auto& received = response.registration_code();
  if (!valid_uuid(received.challenge_id()) || 0 >= received.expires_at()) {
    return rpc_result::kProtocol;
  }
  id_challenge_ = received.challenge_id();
  resend_ms_ = received.resend_after_ms();
  return rpc_result::kOk;
}

std::string_view ripple_client::id_challenge() const {
  return id_challenge_;
}

std::uint32_t ripple_client::resend_after_ms() const {
  return resend_ms_;
}

rpc_result ripple_client::accept(const v1::Session& session, std::string_view expected) {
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
  return rpc_result::kOk;
}

rpc_result ripple_client::register_account(
  std::string_view address,
  std::string_view code,
  std::string_view id_challenge,
  std::string_view id_operation,
  std::string password
) {
  if (0 != id_user_ || !login_identity::valid_recipient(address) || !valid_uuid(id_challenge) || !valid_uuid(id_operation) || password.empty() ||
      6 != code.size() || std::string_view::npos != code.find_first_not_of("0123456789")) {
    clear_token(password);
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_register_();
  input->set_operation_id(id_operation.data(), id_operation.size());
  input->set_challenge_id(id_challenge.data(), id_challenge.size());
  input->set_code(code.data(), code.size());
  input->set_email(address.data(), address.size());
  input->mutable_password()->swap(password);
  v1::Response response;
  return rpc_.call(request, response);
}

rpc_result ripple_client::password_login(std::string_view address, std::string password) {
  if (0 != id_user_ || !login_identity::valid_recipient(address) || password.empty()) {
    clear_token(password);
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_password_login();
  input->set_email(address.data(), address.size());
  input->mutable_password()->swap(password);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept(response.password_login().session(), address) : result;
}

rpc_result ripple_client::resume(std::string_view token_access) {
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

rpc_result ripple_client::refresh(std::string_view token_refresh, std::string_view id_operation) {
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

bool ripple_client::take_inbox_change() {
  return rpc_.take_inbox_change();
}

bool ripple_client::take_group_change() {
  return rpc_.take_group_change();
}

rpc_result ripple_client::call_authenticated(v1::Request& request, v1::Response& response) {
  if (0 >= id_user_) {
    return rpc_result::kInvalid;
  }
  return rpc_.call(request, response);
}

std::int64_t ripple_client::media_conversation(int peer) const {
  return direct_rpc::conversation(id_user_, peer);
}

rpc_result ripple_client::send_media(
  int peer,
  std::string_view id_message,
  std::string_view data,
  std::string_view type_mime,
  int width,
  int height,
  std::int64_t duration_ms
) {
  const auto conversation = media_conversation(peer);
  if (0 == conversation) {
    return rpc_result::kInvalid;
  }
  v1::MessageBody body;
  const auto result = media_.upload(id_message, data, type_mime, width, height, duration_ms, body);
  if (rpc_result::kOk != result) {
    return result;
  }
  return media_.cancelled() ? rpc_result::kUnavailable : publish(conversation, id_message, body);
}

rpc_result ripple_client::publish(std::int64_t conversation, std::string_view id_message, v1::MessageBody& body) {
  v1::Request request;
  auto* input = request.mutable_send_message();
  input->set_conversation_id(conversation);
  input->set_client_message_id(id_message.data(), id_message.size());
  input->mutable_body()->Swap(&body);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& sent = response.send_message();
  if (conversation != sent.key().conversation_id() || 0 >= sent.key().message_id() || 0 >= sent.created_at()) {
    return rpc_result::kProtocol;
  }
  return rpc_result::kOk;
}

rpc_result ripple_client::download(int peer, std::int64_t id_message, std::string_view id_file, std::string_view digest, int size, std::string& data) {
  const auto conversation = media_conversation(peer);
  if (0 == conversation) {
    return rpc_result::kInvalid;
  }
  v1::DownloadChunkRequest source;
  source.mutable_message()->set_conversation_id(conversation);
  source.mutable_message()->set_message_id(id_message);
  return media_.download(source, id_file, digest, size, data);
}

void ripple_client::cancel_transfer() {
  media_.cancel();
}

bool ripple_client::supports_profiles() const {
  return rpc_.supports_profiles() && 10000 <= id_user_;
}

rpc_result ripple_client::accept_profile(int expected, const v1::User& user) {
  if (expected != user.user_id() || 0 >= user.revision() || !message_text::valid_nickname(user.nickname())) {
    return rpc_result::kProtocol;
  }
  if (user.has_avatar()) {
    const auto& avatar = user.avatar();
    if (!valid_uuid(avatar.file_id()) || user.avatar_file_id() != avatar.file_id() || "image/jpeg" != avatar.mime_type() ||
        0 == avatar.size_bytes() || media_transfer::kLimitAvatarBytes < avatar.size_bytes() || media_transfer::kSizeDigest != avatar.sha256().size()) {
      return rpc_result::kProtocol;
    }
  } else if (!user.avatar_file_id().empty()) {
    return rpc_result::kProtocol;
  }
  profile_ = user;
  return rpc_result::kOk;
}

rpc_result ripple_client::find_user(int id_user) {
  profile_.Clear();
  if (1 != id_user && 10000 > id_user) {
    return rpc_result::kNotFound;
  }
  if (id_user_ == id_user) {
    v1::Request request;
    request.mutable_get_profile();
    v1::Response response;
    const auto result = rpc_.call(request, response);
    return rpc_result::kOk == result ? accept_profile(id_user, response.get_profile().account().profile()) : result;
  }
  v1::Request request;
  request.mutable_find_user()->set_user_id(id_user);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept_profile(id_user, response.find_user().user()) : result;
}

rpc_result ripple_client::update_profile(std::string_view id_operation, std::optional<std::string_view> nickname, std::optional<std::string_view> avatar) {
  profile_.Clear();
  if (!supports_profiles()) {
    return rpc_result::kUnsupported;
  }
  if (!valid_uuid(id_operation) || (!nickname && !avatar) || (nickname && !message_text::valid_nickname(*nickname))) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_update_profile();
  input->set_operation_id(id_operation.data(), id_operation.size());
  if (nickname) {
    input->set_nickname(nickname->data(), nickname->size());
  }
  if (avatar) {
    v1::FileInfo file;
    if (!avatar->empty()) {
      const auto status = media_.upload_avatar(id_operation, *avatar, file);
      if (rpc_result::kOk != status) {
        return status;
      }
    }
    input->set_avatar_file_id(file.file_id());
  }
  if (media_.cancelled()) {
    return rpc_result::kUnavailable;
  }
  v1::Response response;
  const auto result = rpc_.call(request, response);
  return rpc_result::kOk == result ? accept_profile(id_user_, response.update_profile().profile()) : result;
}

const v1::User& ripple_client::profile() const {
  return profile_;
}

rpc_result ripple_client::download_avatar(int id_user, std::string_view id_file, std::string_view digest, int size, std::string& data) {
  if (!supports_profiles()) {
    return rpc_result::kUnsupported;
  }
  if (10000 > id_user) {
    return rpc_result::kNotFound;
  }
  v1::DownloadChunkRequest source;
  source.set_user_id(id_user);
  return media_.download(source, id_file, digest, size, data);
}

rpc_result ripple_client::poll(std::int64_t after) {
  if (0 > after || 0 == id_user_) {
    return rpc_result::kInvalid;
  }
  v1::Request request;
  auto* input = request.mutable_get_updates();
  input->set_after_seq(after);
  input->set_limit(64);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  if (!response.get_updates().events().empty()) {
    return rpc_result::kProtocol;
  }
  return rpc_result::kOk;
}

rpc_result ripple_client::await_updates(std::int64_t after, int timeout_ms) {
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
  return 0 == event.sync_seq() ? rpc_result::kOk : rpc_result::kProtocol;
}

void ripple_client::wake() const {
  rpc_.wake();
}

rpc_result ripple_client::logout() {
  v1::Request request;
  request.mutable_logout();
  v1::Response response;
  return rpc_.call(request, response);
}

int ripple_client::id_user() const {
  return id_user_;
}

std::string_view ripple_client::token(bool refresh) const {
  return refresh ? token_refresh_ : token_access_;
}

}
