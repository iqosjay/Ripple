#pragma once

#include <cstdint>

#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "media_transfer.h"

namespace ripple {

class demo_client {
 public:
  static constexpr int kSizeTokenBytes = 32;  // Reject truncated credentials before replacing local tokens.

  demo_client();
  ~demo_client();
  rpc_result open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device);
  rpc_result request_code(int id_demo, std::string_view address, std::string_view id_operation);
  std::string_view id_challenge() const;
  std::uint32_t resend_after_ms() const;
  rpc_result login(std::string_view code);
  rpc_result register_account(std::string_view address, std::string_view code, std::string_view id_challenge, std::string_view id_operation, std::string password);
  rpc_result password_login(std::string_view address, std::string password);
  rpc_result resume(std::string_view token_access);
  rpc_result refresh(std::string_view token_refresh, std::string_view id_operation);
  rpc_result send(std::string_view id_message, std::string_view text);
  rpc_result call_authenticated(v1::Request& request, v1::Response& response);
  bool take_group_change();
  bool take_inbox_change();
  rpc_result send_media(
    int peer,
    std::string_view id_message,
    std::string_view data,
    std::string_view type_mime,
    int width,
    int height,
    std::int64_t duration_ms
  );
  rpc_result download(int peer, std::int64_t id_message, std::string_view id_file, std::string_view digest, int size, std::string& data);
  void cancel_transfer();
  bool supports_message_events() const;
  rpc_result report_read(const std::vector<std::int64_t>& ids);
  rpc_result delete_messages(std::string_view id_operation, const std::vector<std::int64_t>& ids, bool for_everyone);
  bool supports_profiles() const;
  rpc_result find_user(int id_user);
  rpc_result update_profile(std::string_view id_operation, std::optional<std::string_view> nickname, std::optional<std::string_view> avatar);
  const v1::User& profile() const;
  rpc_result download_avatar(int id_user, std::string_view id_file, std::string_view digest, int size, std::string& data);
  rpc_result poll(std::int64_t after);
  rpc_result await_updates(std::int64_t after, int timeout_ms);
  void wake() const;
  rpc_result logout();
  int id_user() const;
  std::string_view token(bool refresh) const;
  const v1::GetUpdatesResponse& batch() const;

 private:
  rpc_result accept(const v1::Session& session, std::string_view expected);
  std::int64_t media_conversation(int peer) const;
  rpc_result publish(std::int64_t conversation, std::string_view id_message, v1::MessageBody& body);
  rpc_result accept_profile(int expected, const v1::User& user);

  rpc_session rpc_;               // Authenticated identities and demo challenges belong to this stream.
  media_transfer media_;          // Keep uploads and downloads on the authenticated session.
  int id_demo_ = 0;               // The public fixtures do not support reconnecting a challenge.
  std::uint32_t resend_ms_ = 0;   // Server delay for this recipient, including rate-limit responses.
  std::string id_challenge_;      // Preserve the challenge for a mistyped code.
  int id_user_ = 0;               // Publish only after checking the complete response.
  std::string token_access_;      // Resume confirms the account without issuing credentials.
  std::string token_refresh_;     // Replace both tokens together.
  v1::GetUpdatesResponse batch_;  // Retain only one validated batch for the Java caller.
  v1::User profile_;              // Profile queries never alter the signed-in account identity.
};

}
