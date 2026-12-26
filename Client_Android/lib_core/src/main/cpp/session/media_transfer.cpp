#include "media_transfer.h"

#include <cstddef>

#include <algorithm>
#include <limits>

#include <openssl/evp.h>

namespace ripple {
namespace {

constexpr std::uint32_t kSizeChunk = 64 * 1024;
constexpr int kLimitDimension = 4096;
constexpr std::string_view kMimeImage = "image/jpeg";
constexpr std::string_view kMimeVideo = "video/mp4";
constexpr std::string_view kNameVideo = "round.mp4";

// Never forward a local file name, path or provider identifier to another user.
std::string_view name_for(std::string_view type_mime) {
  if (kMimeImage == type_mime) {
    return "image.jpg";
  }
  if (kMimeVideo == type_mime) {
    return kNameVideo;
  }
  if ("audio/mp4" == type_mime) {
    return "audio.m4a";
  }
  if ("audio/mpeg" == type_mime) {
    return "audio.mp3";
  }
  if ("audio/ogg" == type_mime) {
    return "audio.ogg";
  }
  if ("audio/aac" == type_mime) {
    return "audio.aac";
  }
  if ("audio/wav" == type_mime) {
    return "audio.wav";
  }
  if ("audio/flac" == type_mime) {
    return "audio.flac";
  }
  if ("audio/webm" == type_mime) {
    return "audio.webm";
  }
  if ("audio/3gpp" == type_mime) {
    return "audio.3gp";
  }
  if ("audio/opus" == type_mime) {
    return "audio.opus";
  }
  return {};
}

std::string sha256(std::string_view data) {
  std::string digest(media_transfer::kSizeDigest, '\0');
  unsigned int size = 0;
  const auto bytes = reinterpret_cast<unsigned char*>(digest.data());
  if (1 != EVP_Digest(data.data(), data.size(), bytes, &size, EVP_sha256(), nullptr) || media_transfer::kSizeDigest != size) {
    return {};
  }
  return digest;
}

bool valid_dimensions(std::int64_t width, std::int64_t height) {
  return 0 < width && kLimitDimension >= width && 0 < height && kLimitDimension >= height;
}

}

media_transfer::media_transfer(rpc_session& rpc) : rpc_(rpc), cancelled_(false) {}

const v1::FileInfo* media_transfer::file(const v1::MessageBody& body) {
  if (body.has_image()) {
    return &body.image().image();
  }
  if (body.has_audio()) {
    return &body.audio().file();
  }
  if (body.has_file()) {
    return &body.file();
  }
  return nullptr;
}

bool media_transfer::valid(const v1::MessageBody& body) {
  const auto* info = file(body);
  if (nullptr == info || !valid_uuid(info->file_id()) || kSizeDigest != info->sha256().size() || 0 == info->size_bytes() || kLimitBytes < info->size_bytes()) {
    return false;
  }
  if (body.has_image()) {
    const auto& image = body.image();
    return kMimeImage == info->mime_type() && valid_dimensions(image.width(), image.height());
  }
  if (body.has_file()) {
    // The protocol reserves this exact FileInfo pair for round videos. Other files are not playable media.
    return kMimeVideo == info->mime_type() && kNameVideo == info->name();
  }
  const std::string_view mime = info->mime_type();
  const auto duration = body.audio().duration_ms();
  return kMimeImage != mime && kMimeVideo != mime && !name_for(mime).empty() && 0 < duration && std::numeric_limits<std::int64_t>::max() >= duration;
}

rpc_result media_transfer::upload(
  std::string_view id_message,
  std::string_view data,
  std::string_view type_mime,
  int width,
  int height,
  std::int64_t duration_ms,
  v1::MessageBody& body
) {
  const auto name = name_for(type_mime);
  const bool image = kMimeImage == type_mime;
  const bool video = kMimeVideo == type_mime;
  if (!valid_uuid(id_message) || name.empty() || data.empty() || kLimitBytes < data.size()) {
    return rpc_result::kInvalid;
  }
  const bool dimensions = image ? valid_dimensions(width, height) : 0 == width && 0 == height;
  const bool duration = image || video ? 0 == duration_ms : 0 < duration_ms;
  if (!dimensions || !duration) {
    return rpc_result::kInvalid;
  }
  v1::FileInfo completed;
  const auto result = upload_file(id_message, data, v1::FILE_PURPOSE_CHAT, name, type_mime, completed);
  if (rpc_result::kOk != result) {
    return result;
  }
  if (image) {
    auto* content = body.mutable_image();
    content->set_width(static_cast<std::uint32_t>(width));
    content->set_height(static_cast<std::uint32_t>(height));
    content->mutable_image()->Swap(&completed);
  } else if (video) {
    body.mutable_file()->Swap(&completed);
  } else {
    auto* content = body.mutable_audio();
    content->set_duration_ms(static_cast<std::uint64_t>(duration_ms));
    content->mutable_file()->Swap(&completed);
  }
  return rpc_result::kOk;
}

rpc_result media_transfer::upload_avatar(std::string_view operation, std::string_view data, v1::FileInfo& completed) {
  if (!valid_uuid(operation) || data.empty() || kLimitAvatarBytes < data.size()) {
    return rpc_result::kInvalid;
  }
  return upload_file(operation, data, v1::FILE_PURPOSE_USER_AVATAR, "avatar.jpg", kMimeImage, completed);
}

rpc_result media_transfer::upload_file(
  std::string_view operation,
  std::string_view data,
  v1::FilePurpose purpose,
  std::string_view name,
  std::string_view type_mime,
  v1::FileInfo& completed
) {
  if (cancelled()) {
    return rpc_result::kUnavailable;
  }
  const auto digest = sha256(data);
  if (digest.empty()) {
    return rpc_result::kIo;
  }

  v1::Request request;
  auto* input = request.mutable_begin_upload();
  // Give the upload a distinct, stable UUID across reconnects without changing the version or variant bits.
  std::string id_operation(operation);
  id_operation.front() ^= 1;
  input->set_operation_id(id_operation);
  input->set_purpose(purpose);
  input->set_name(name.data(), name.size());
  input->set_mime_type(type_mime.data(), type_mime.size());
  input->set_size_bytes(data.size());
  input->set_sha256(digest);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& start = response.begin_upload();
  if (!valid_uuid(start.upload_id()) || kSizeChunk != start.chunk_bytes() || data.size() < start.next_offset()) {
    return rpc_result::kProtocol;
  }
  const auto status = transfer(start, data, completed);
  if (rpc_result::kOk != status) {
    // A lost reply or expired credential can be retried with the same upload operation.
    if (rpc_result::kInvalid == status || rpc_result::kUnavailable == status) {
      abandon(start.upload_id());
    }
    return status;
  }
  if (!valid_uuid(completed.file_id()) || name != completed.name() || type_mime != completed.mime_type() ||
      data.size() != completed.size_bytes() || digest != completed.sha256()) {
    return rpc_result::kProtocol;
  }
  return rpc_result::kOk;
}

rpc_result media_transfer::progress(std::string_view id_upload, std::uint64_t& offset, v1::FileInfo& file) {
  v1::Request request;
  request.mutable_get_upload()->set_upload_id(id_upload.data(), id_upload.size());
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk != result) {
    return result;
  }
  const auto& current = response.get_upload();
  offset = current.next_offset();
  if (current.has_completed()) {
    file = current.completed();
    if (!valid_uuid(file.file_id()) || offset != file.size_bytes()) {
      return rpc_result::kProtocol;
    }
  }
  return rpc_result::kOk;
}

rpc_result media_transfer::transfer(const v1::BeginUploadResponse& start, std::string_view data, v1::FileInfo& file) {
  const auto& id_upload = start.upload_id();
  auto offset = start.next_offset();
  bool query = 0 != offset;
  bool realigned = false;
  for (;;) {
    if (cancelled()) {
      return rpc_result::kUnavailable;
    }
    if (query) {
      const auto status = progress(id_upload, offset, file);
      if (rpc_result::kOk != status || !file.file_id().empty()) {
        return status;
      }
      query = false;
      continue;
    }
    if (data.size() == offset) {
      break;
    }
    if (data.size() < offset || 0 != offset % kSizeChunk) {
      return rpc_result::kProtocol;
    }
    const auto part = data.substr(static_cast<std::size_t>(offset), kSizeChunk);
    v1::Request request;
    auto* input = request.mutable_upload_chunk();
    input->set_upload_id(id_upload);
    input->set_offset(offset);
    input->set_data(part.data(), part.size());
    v1::Response response;
    const auto result = rpc_.call(request, response);
    if (v1::ERROR_CODE_CHUNK_OFFSET == response.error().code()) {
      // Only resend from the server's contiguous prefix. Bound recovery against a stale or broken peer.
      if (realigned) {
        return rpc_result::kInvalid;
      }
      query = true;
      realigned = true;
      continue;
    }
    if (rpc_result::kOk != result) {
      return result;
    }
    offset += part.size();
    if (offset != response.upload_chunk().next_offset()) {
      return rpc_result::kProtocol;
    }
  }
  v1::Request request;
  request.mutable_finish_upload()->set_upload_id(id_upload);
  v1::Response response;
  const auto result = rpc_.call(request, response);
  if (rpc_result::kOk == result) {
    file = response.finish_upload().file();
  }
  return result;
}

void media_transfer::abandon(std::string_view id_upload) {
  v1::Request request;
  request.mutable_cancel_upload()->set_upload_id(id_upload.data(), id_upload.size());
  v1::Response response;
  rpc_.call(request, response);
}

rpc_result media_transfer::download(const v1::DownloadChunkRequest& source, std::string_view id_file, std::string_view digest, int size, std::string& data) {
  if (!valid_uuid(id_file) || kSizeDigest != digest.size() || 0 >= size || kLimitBytes < size) {
    return rpc_result::kInvalid;
  }
  if (source.has_user_id()) {
    if (0 >= source.user_id() || kLimitAvatarBytes < size) {
      return rpc_result::kInvalid;
    }
  } else if (0 >= source.message().message_id() || 0 >= source.message().conversation_id()) {
    return rpc_result::kInvalid;
  }
  const auto length = static_cast<std::size_t>(size);
  std::string buffer;
  buffer.reserve(length);
  while (buffer.size() < length) {
    if (cancelled()) {
      return rpc_result::kUnavailable;
    }
    const auto count = std::min<std::size_t>(kSizeChunk, length - buffer.size());
    v1::Request request;
    auto* input = request.mutable_download_chunk();
    *input = source;
    input->set_file_id(id_file.data(), id_file.size());
    input->set_offset(buffer.size());
    input->set_length(static_cast<std::uint32_t>(count));
    v1::Response response;
    const auto result = rpc_.call(request, response);
    if (rpc_result::kOk != result) {
      return result;
    }
    const auto& part = response.download_chunk();
    if (buffer.size() != part.offset() || count != part.data().size() || part.eof() != (length == buffer.size() + count)) {
      return rpc_result::kProtocol;
    }
    buffer.append(part.data());
  }
  if (cancelled()) {
    return rpc_result::kUnavailable;
  }
  if (digest != sha256(buffer)) {
    return rpc_result::kProtocol;
  }
  data.swap(buffer);
  return rpc_result::kOk;
}

void media_transfer::cancel() {
  cancelled_.store(true);
}

bool media_transfer::cancelled() const {
  return cancelled_.load();
}

}
