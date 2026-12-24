#pragma once

#include <cstdint>

#include <atomic>
#include <string>
#include <string_view>

#include "../transport/rpc_session.h"

namespace ripple {

class media_transfer {
 public:
  static constexpr int kLimitBytes = 16 * 1024 * 1024;   // Bound both JNI copies and the assembled download.
  static constexpr int kLimitAvatarBytes = 1024 * 1024;  // Avatar uploads use a separate authorization scope.
  static constexpr int kSizeDigest = 32;                 // SHA-256 travels as binary bytes.

  explicit media_transfer(rpc_session& rpc);
  static const v1::FileInfo* file(const v1::MessageBody& body);
  static bool valid(const v1::MessageBody& body);
  rpc_result upload(
    std::string_view id_message,
    std::string_view data,
    std::string_view type_mime,
    int width,
    int height,
    std::int64_t duration_ms,
    v1::MessageBody& body
  );
  rpc_result upload_avatar(std::string_view operation, std::string_view data, v1::FileInfo& completed);
  rpc_result download(const v1::DownloadChunkRequest& source, std::string_view id_file, std::string_view digest, int size, std::string& data);
  void cancel();
  bool cancelled() const;

 private:
  rpc_result upload_file(
    std::string_view operation,
    std::string_view data,
    v1::FilePurpose purpose,
    std::string_view name,
    std::string_view type_mime,
    v1::FileInfo& completed
  );
  rpc_result transfer(const v1::BeginUploadResponse& start, std::string_view data, v1::FileInfo& file);
  rpc_result progress(std::string_view id_upload, std::uint64_t& offset, v1::FileInfo& file);
  void abandon(std::string_view id_upload);

  rpc_session& rpc_;            // Use the authenticated stream, including pushes interleaved with chunk replies.
  std::atomic_bool cancelled_;  // Teardown may run on another thread. Stop only between complete RPCs.
};

}
