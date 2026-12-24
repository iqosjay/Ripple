#include "jni_demo_client.h"

#include <cstddef>
#include <cstdint>

#include <array>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "chat_sync.h"
#include "demo_client.h"
#include "login_identity.h"
#include "message_text.h"

namespace {

using ripple::demo_client;
using ripple::media_transfer;
using ripple::rpc_result;

demo_client* client(jlong handle) {
  return reinterpret_cast<demo_client*>(handle);
}

// Copy bounded inputs before any network wait. No JNI reference is retained by the native session.
std::string read_bytes(JNIEnv* env, jbyteArray array, int limit) {
  if (nullptr == array || env->ExceptionCheck()) {
    return {};
  }
  const auto length = env->GetArrayLength(array);
  if (0 >= length || limit < length) {
    return {};
  }
  std::string bytes(static_cast<std::size_t>(length), '\0');
  env->GetByteArrayRegion(array, 0, length, reinterpret_cast<jbyte*>(bytes.data()));
  if (env->ExceptionCheck()) {
    return {};
  }
  return bytes;
}

jbyteArray copy_bytes(JNIEnv* env, std::string_view bytes) {
  if (env->ExceptionCheck()) {
    return nullptr;
  }
  const auto length = static_cast<jsize>(bytes.size());
  const auto array = env->NewByteArray(length);
  if (nullptr != array && 0 < length) {
    env->SetByteArrayRegion(array, 0, length, reinterpret_cast<const jbyte*>(bytes.data()));
  }
  return array;
}

std::vector<std::int64_t> read_ids(JNIEnv* env, jlongArray array) {
  if (nullptr == array || env->ExceptionCheck()) {
    return {};
  }
  const auto length = env->GetArrayLength(array);
  if (0 >= length || ripple::chat_sync::kLimitIds < length) {
    return {};
  }
  std::array<jlong, ripple::chat_sync::kLimitIds> ids;
  env->GetLongArrayRegion(array, 0, length, ids.data());
  if (env->ExceptionCheck()) {
    return {};
  }
  return std::vector<std::int64_t>(ids.begin(), ids.begin() + length);
}

jobject make_message(JNIEnv* env, jclass type, jmethodID constructor, const ripple::v1::ChatMessage& message) {
  const auto& body = message.body();
  jvalue fields[12]{};
  fields[0].j = static_cast<jlong>(message.key().message_id());
  fields[1].j = static_cast<jlong>(message.created_at());
  fields[2].i = static_cast<jint>(message.sender_id());
  const auto* file = media_transfer::file(body);
  if (nullptr != file) {
    fields[4].l = copy_bytes(env, file->mime_type());
    if (body.has_image()) {
      fields[5].i = static_cast<jint>(body.image().width());
      fields[6].i = static_cast<jint>(body.image().height());
    } else if (body.has_audio()) {
      fields[7].j = static_cast<jlong>(body.audio().duration_ms());
    }
    fields[8].j = static_cast<jlong>(file->size_bytes());
    fields[9].l = copy_bytes(env, file->file_id());
    fields[10].l = copy_bytes(env, file->sha256());
  } else {
    fields[3].l = copy_bytes(env, body.text().text());
  }
  fields[11].z = message.my_receipt().has_read_at() || 0 < message.author_summary().read();
  return env->ExceptionCheck() ? nullptr : env->NewObjectA(type, constructor, fields);
}

jobject make_update(
  JNIEnv* env,
  jclass type,
  jmethodID constructor,
  jclass type_message,
  jmethodID constructor_message,
  const ripple::v1::SyncEvent& event
) {
  jvalue fields[5]{};
  fields[0].j = static_cast<jlong>(event.sync_seq());
  if (event.has_message()) {
    fields[1].l = make_message(env, type_message, constructor_message, event.message());
    if (nullptr == fields[1].l) {
      return nullptr;
    }
  } else if (event.has_receipt() && event.receipt().receipt().has_read_at()) {
    const auto& receipt = event.receipt().receipt();
    fields[2].j = static_cast<jlong>(receipt.key().message_id());
    fields[3].i = static_cast<jint>(receipt.user_id());
  } else if (event.has_deleted()) {
    const auto& deleted = event.deleted();
    const auto count = deleted.message_ids_size();
    if (0 >= count || ripple::chat_sync::kLimitIds < count) {
      return nullptr;
    }
    std::array<jlong, ripple::chat_sync::kLimitIds> ids;
    for (int index = 0; index < count; ++index) {
      ids[index] = static_cast<jlong>(deleted.message_ids(index));
    }
    const auto array = env->NewLongArray(count);
    if (nullptr == array) {
      return nullptr;
    }
    env->SetLongArrayRegion(array, 0, count, ids.data());
    fields[4].l = array;
  }
  return env->ExceptionCheck() ? nullptr : env->NewObjectA(type, constructor, fields);
}

template<typename operation>
jint run(jlong handle, operation invoke) {
  if (0 == handle) {
    return static_cast<jint>(rpc_result::kIo);
  }
  try {
    return static_cast<jint>(invoke(*client(handle)));
  } catch (...) {
    return static_cast<jint>(rpc_result::kIo);
  }
}

}

FXN_DEMO_CLIENT(jint, nativeOpen, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device) {
  try {
    const auto address = read_bytes(env, ip, 15);
    const auto pem = read_bytes(env, pem_ca, ripple::kLimitPemBytes);
    const auto id = read_bytes(env, id_device, 16);
    if (address.empty() || pem.empty() || id.empty() || 1 > port || 65535 < port) {
      return static_cast<jint>(rpc_result::kInvalid);
    }
    auto instance = std::make_unique<demo_client>();
    const auto result = instance->open(address, static_cast<std::uint16_t>(port), pem, id);
    if (rpc_result::kOk == result) {
      const auto handle = reinterpret_cast<jlong>(instance.get());
      env->SetLongArrayRegion(connection, 0, 1, &handle);
      if (!env->ExceptionCheck()) {
        instance.release();
      }
    }
    return static_cast<jint>(result);
  } catch (...) {
    return static_cast<jint>(rpc_result::kIo);
  }
}

FXN_DEMO_CLIENT(jboolean, nativeValidEmail, jbyteArray address) {
  try {
    return ripple::login_identity::valid_recipient(read_bytes(env, address, ripple::login_identity::kLimitEmailBytes));
  } catch (...) {
    return JNI_FALSE;
  }
}

FXN_DEMO_CLIENT(jint, nativeRequestCode, jlong handle, jint id_demo, jbyteArray address, jbyteArray id_operation) {
  return run(handle, [&](demo_client& instance) {
    return instance.request_code(id_demo, read_bytes(env, address, ripple::login_identity::kLimitEmailBytes), read_bytes(env, id_operation, 16));
  });
}

FXN_DEMO_CLIENT(jbyteArray, nativeChallengeId, jlong handle) {
  return copy_bytes(env, client(handle)->id_challenge());
}

FXN_DEMO_CLIENT(jlong, nativeResendAfterMs, jlong handle) {
  return client(handle)->resend_after_ms();
}

FXN_DEMO_CLIENT(jint, nativeLogin, jlong handle, jbyteArray code, jbyteArray address, jbyteArray id_challenge, jbyteArray id_operation) {
  return run(handle, [&](demo_client& instance) {
    const auto email = read_bytes(env, address, ripple::login_identity::kLimitEmailBytes);
    return instance.login(read_bytes(env, code, 6), email, read_bytes(env, id_challenge, 16), read_bytes(env, id_operation, 16));
  });
}

FXN_DEMO_CLIENT(jint, nativeResume, jlong handle, jbyteArray token_access) {
  return run(handle, [&](demo_client& instance) {
    return instance.resume(read_bytes(env, token_access, demo_client::kSizeTokenBytes));
  });
}

FXN_DEMO_CLIENT(jint, nativeRefresh, jlong handle, jbyteArray token_refresh, jbyteArray id_operation) {
  return run(handle, [&](demo_client& instance) {
    return instance.refresh(read_bytes(env, token_refresh, demo_client::kSizeTokenBytes), read_bytes(env, id_operation, 16));
  });
}

FXN_DEMO_CLIENT(jint, nativeSend, jlong handle, jbyteArray id_message, jbyteArray text) {
  return run(handle, [&](demo_client& instance) {
    return instance.send(read_bytes(env, id_message, 16), read_bytes(env, text, ripple::message_text::kLimitBytes));
  });
}

FXN_DEMO_CLIENT(jint, nativeSendMedia, jlong handle, jbyteArray id_message, jbyteArray data, jbyteArray type_mime, jint width, jint height, jlong duration_ms) {
  return run(handle, [&](demo_client& instance) {
    const auto id = read_bytes(env, id_message, 16);
    const auto mime = read_bytes(env, type_mime, 32);
    const auto bytes = read_bytes(env, data, media_transfer::kLimitBytes);
    return instance.send_media(id, bytes, mime, width, height, duration_ms);
  });
}

FXN_DEMO_CLIENT(jboolean, nativeSupportsProfiles, jlong handle) {
  return client(handle)->supports_profiles();
}

FXN_DEMO_CLIENT(jint, nativeFindUser, jlong handle, jint id_user) {
  return run(handle, [id_user](demo_client& instance) {
    return instance.find_user(id_user);
  });
}

FXN_DEMO_CLIENT(jint, nativeUpdateProfile, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar) {
  return run(handle, [&](demo_client& instance) {
    const auto id = read_bytes(env, id_operation, 16);
    const auto name = read_bytes(env, nickname, ripple::message_text::kLimitNicknameBytes);
    const auto data = read_bytes(env, avatar, media_transfer::kLimitAvatarBytes);
    // Never interpret a rejected oversized upload as the explicit empty-avatar removal.
    if (env->ExceptionCheck() || (nullptr != avatar && data.empty() && 0 != env->GetArrayLength(avatar))) {
      return rpc_result::kInvalid;
    }
    const auto name_field = nullptr == nickname ? std::nullopt : std::optional<std::string_view>(name);
    const auto avatar_field = nullptr == avatar ? std::nullopt : std::optional<std::string_view>(data);
    return instance.update_profile(id, name_field, avatar_field);
  });
}

FXN_DEMO_CLIENT(jobject, nativeProfile, jlong handle) {
  const auto& profile = client(handle)->profile();
  if (0 == profile.user_id()) {
    return nullptr;
  }
  const auto type = env->FindClass("com/roy/android/ripple/core/DemoClient$Profile");
  if (nullptr == type) {
    return nullptr;
  }
  const auto constructor = env->GetMethodID(type, "<init>", "(I[BJ[B[BI)V");
  if (nullptr == constructor) {
    return nullptr;
  }
  jvalue fields[6]{};
  fields[0].i = static_cast<jint>(profile.user_id());
  fields[1].l = copy_bytes(env, profile.nickname());
  fields[2].j = static_cast<jlong>(profile.revision());
  fields[3].l = copy_bytes(env, profile.avatar_file_id());
  fields[4].l = copy_bytes(env, profile.avatar().sha256());
  fields[5].i = static_cast<jint>(profile.avatar().size_bytes());
  return env->ExceptionCheck() ? nullptr : env->NewObjectA(type, constructor, fields);
}

FXN_DEMO_CLIENT(jint, nativeDownload, jlong handle, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data) {
  return run(handle, [&](demo_client& instance) {
    if (nullptr == data || (0 == id_user) == (0 == id_message)) {
      return rpc_result::kInvalid;
    }
    const auto size = env->GetArrayLength(data);
    const auto id = read_bytes(env, id_file, 16);
    const auto sha256 = read_bytes(env, digest, media_transfer::kSizeDigest);
    std::string bytes;
    const auto result = 0 == id_user ? instance.download(id_message, id, sha256, size, bytes) : instance.download_avatar(id_user, id, sha256, size, bytes);
    if (rpc_result::kOk == result) {
      env->SetByteArrayRegion(data, 0, size, reinterpret_cast<const jbyte*>(bytes.data()));
    }
    return result;
  });
}

FXN_DEMO_CLIENT(void, nativeCancelTransfer, jlong handle) {
  client(handle)->cancel_transfer();
}

FXN_DEMO_CLIENT(jint, nativePoll, jlong handle, jlong after) {
  return run(handle, [after](demo_client& instance) {
    return instance.poll(after);
  });
}

FXN_DEMO_CLIENT(jint, nativeAwaitUpdates, jlong handle, jlong after, jint timeout_ms) {
  return run(handle, [after, timeout_ms](demo_client& instance) {
    return instance.await_updates(after, timeout_ms);
  });
}

FXN_DEMO_CLIENT(void, nativeWake, jlong handle) {
  client(handle)->wake();
}

FXN_DEMO_CLIENT(jint, nativeLogout, jlong handle) {
  return run(handle, [](demo_client& instance) {
    return instance.logout();
  });
}

FXN_DEMO_CLIENT(jint, nativeUserId, jlong handle) {
  return client(handle)->id_user();
}

FXN_DEMO_CLIENT(jbyteArray, nativeToken, jlong handle, jboolean refresh) {
  return copy_bytes(env, client(handle)->token(refresh));
}

FXN_DEMO_CLIENT(jint, nativeReportRead, jlong handle, jlongArray ids) {
  return run(handle, [&](demo_client& instance) {
    return instance.report_read(read_ids(env, ids));
  });
}

FXN_DEMO_CLIENT(jint, nativeDeleteMessages, jlong handle, jbyteArray id_operation, jlongArray ids, jboolean for_everyone) {
  return run(handle, [&](demo_client& instance) {
    const auto operation = read_bytes(env, id_operation, 16);
    return instance.delete_messages(operation, read_ids(env, ids), JNI_TRUE == for_everyone);
  });
}

FXN_DEMO_CLIENT(jboolean, nativeSupportsMessageEvents, jlong handle) {
  return client(handle)->supports_message_events();
}

FXN_DEMO_CLIENT(jobjectArray, nativeUpdates, jlong handle) {
  const auto type_message = env->FindClass("com/roy/android/ripple/core/DemoClient$Message");
  if (nullptr == type_message) {
    return nullptr;
  }
  const auto constructor_message = env->GetMethodID(type_message, "<init>", "(JJI[B[BIIJJ[B[BZ)V");
  if (nullptr == constructor_message) {
    return nullptr;
  }
  const auto type = env->FindClass("com/roy/android/ripple/core/DemoClient$Update");
  if (nullptr == type) {
    return nullptr;
  }
  const auto constructor = env->GetMethodID(type, "<init>", "(JLcom/roy/android/ripple/core/DemoClient$Message;JI[J)V");
  if (nullptr == constructor) {
    return nullptr;
  }
  const auto& batch = client(handle)->batch();
  const auto array = env->NewObjectArray(batch.events_size(), type, nullptr);
  if (nullptr == array) {
    return nullptr;
  }
  for (int index = 0; index < batch.events_size(); ++index) {
    // Release each message's temporary byte arrays before constructing the next entry.
    if (0 > env->PushLocalFrame(8)) {
      return nullptr;
    }
    const auto item = make_update(env, type, constructor, type_message, constructor_message, batch.events(index));
    const bool created = nullptr != item && !env->ExceptionCheck();
    if (created) {
      env->SetObjectArrayElement(array, index, item);
    }
    env->PopLocalFrame(nullptr);
    if (!created || env->ExceptionCheck()) {
      return nullptr;
    }
  }
  return array;
}

FXN_DEMO_CLIENT(jboolean, nativeHasMore, jlong handle) {
  return client(handle)->batch().has_more();
}

FXN_DEMO_CLIENT(void, nativeClose, jlong handle) {
  delete client(handle);
}
