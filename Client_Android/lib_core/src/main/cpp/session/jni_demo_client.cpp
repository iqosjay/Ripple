#include "jni_demo_client.h"

#include <cstddef>
#include <cstdint>

#include <memory>
#include <string>
#include <string_view>

#include "demo_client.h"

namespace {

using ripple::demo_client;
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
  const auto length = static_cast<jsize>(bytes.size());
  const auto array = env->NewByteArray(length);
  if (nullptr != array && 0 < length) {
    env->SetByteArrayRegion(array, 0, length, reinterpret_cast<const jbyte*>(bytes.data()));
  }
  return array;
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

FXN_DEMO_CLIENT(jint, nativeRequestCode, jlong handle, jint id_user) {
  return run(handle, [id_user](demo_client& instance) {
    return instance.request_code(id_user);
  });
}

FXN_DEMO_CLIENT(jint, nativeLogin, jlong handle, jbyteArray code) {
  return run(handle, [&](demo_client& instance) {
    return instance.login(read_bytes(env, code, 6));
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
    return instance.send(read_bytes(env, id_message, 16), read_bytes(env, text, demo_client::kLimitTextBytes));
  });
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

FXN_DEMO_CLIENT(jobjectArray, nativeMessages, jlong handle) {
  const auto type = env->FindClass("com/roy/android/ripple/core/DemoClient$Message");
  if (nullptr == type) {
    return nullptr;
  }
  const auto constructor = env->GetMethodID(type, "<init>", "(JJI[B)V");
  if (nullptr == constructor) {
    return nullptr;
  }
  const auto& page = client(handle)->page();
  const auto array = env->NewObjectArray(page.events_size(), type, nullptr);
  if (nullptr == array) {
    return nullptr;
  }
  for (int index = 0; index < page.events_size(); ++index) {
    const auto& event = page.events(index);
    const auto& message = event.message();
    const auto text = copy_bytes(env, message.body().text().text());
    if (nullptr == text || env->ExceptionCheck()) {
      return nullptr;
    }
    const auto id = static_cast<jlong>(event.sync_seq());
    const auto time = static_cast<jlong>(message.created_at());
    const auto item = env->NewObject(type, constructor, id, time, static_cast<jint>(message.sender_id()), text);
    env->DeleteLocalRef(text);
    if (nullptr == item || env->ExceptionCheck()) {
      return nullptr;
    }
    env->SetObjectArrayElement(array, index, item);
    env->DeleteLocalRef(item);
    if (env->ExceptionCheck()) {
      return nullptr;
    }
  }
  return array;
}

FXN_DEMO_CLIENT(jboolean, nativeHasMore, jlong handle) {
  return client(handle)->page().has_more();
}

FXN_DEMO_CLIENT(void, nativeClose, jlong handle) {
  delete client(handle);
}
