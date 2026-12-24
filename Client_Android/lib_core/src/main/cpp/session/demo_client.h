#pragma once

#include <cstdint>

#include <string>
#include <string_view>

#include "media_transfer.h"

namespace ripple {

class demo_client {
 public:
  static constexpr int kLimitTextBytes = 4096;  // Enforce the same UTF-8 byte limit as the demo server.
  static constexpr int kSizeTokenBytes = 32;    // Reject truncated credentials before replacing local tokens.

  demo_client();
  ~demo_client();
  rpc_result open(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device);
  rpc_result request_code(int id_user);
  rpc_result login(std::string_view code);
  rpc_result resume(std::string_view token_access);
  rpc_result refresh(std::string_view token_refresh, std::string_view id_operation);
  rpc_result send(std::string_view id_message, std::string_view text);
  rpc_result send_media(
    std::string_view id_message,
    std::string_view data,
    std::string_view type_mime,
    int width,
    int height,
    std::int64_t duration_ms
  );
  rpc_result download(std::int64_t id_message, std::string_view id_file, std::string_view digest, int size, std::string& data);
  void cancel_transfer();
  rpc_result poll(std::int64_t after);
  rpc_result await_updates(std::int64_t after, int timeout_ms);
  void wake() const;
  rpc_result logout();
  int id_user() const;
  std::string_view token(bool refresh) const;
  const v1::GetUpdatesResponse& page() const;

 private:
  rpc_result accept(const v1::Session& session, int id_user_expected);
  rpc_result publish(std::string_view id_message, v1::MessageBody& body);

  rpc_session rpc_;              // The challenge and authenticated identity belong to this stream.
  media_transfer media_;         // Keep uploads and downloads on the authenticated session.
  int id_user_requested_ = 0;    // Reject a login response for a different demo account.
  std::string id_challenge_;     // Preserve the challenge for a mistyped code.
  int id_user_ = 0;              // Publish only after checking the complete response.
  std::string token_access_;     // Resume confirms the account without issuing credentials.
  std::string token_refresh_;    // Replace both tokens together.
  v1::GetUpdatesResponse page_;  // Retain only one validated page for the Java caller.
};

}
