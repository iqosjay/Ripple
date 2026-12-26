#include "jni_ripple_client.h"

#include <cstddef>
#include <cstdint>

#include <array>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "session/chat_sync.h"
#include "session/direct_rpc.h"
#include "session/group_rpc.h"
#include "session/login_identity.h"
#include "session/message_text.h"
#include "session/ripple_client.h"

namespace {

using ripple::ripple_client;
using ripple::media_transfer;
using ripple::rpc_result;

ripple_client* client(jlong handle) {
  return reinterpret_cast<ripple_client*>(handle);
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

jobject make_profile(JNIEnv* env, const ripple::v1::User& profile) {
  if (0 == profile.user_id()) {
    return nullptr;
  }
  const auto type = env->FindClass("com/roy/android/ripple/core/RippleClient$Profile");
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
  jvalue fields[14]{};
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
  fields[12].z = 0 < message.author_summary().delivered();
  fields[13].l = copy_bytes(env, message.client_message_id());
  return env->ExceptionCheck() ? nullptr : env->NewObjectA(type, constructor, fields);
}

bool fill_group(JNIEnv* env, jobject output, const ripple::v1::Response& reply) {
  const auto type = env->GetObjectClass(output);
  if (nullptr == type) {
    return false;
  }
  if (reply.has_create_group() || reply.has_list_groups() || reply.has_get_group()) {
    const auto add = env->GetMethodID(type, "addGroup", "(II[BJ[B[B[B)V");
    if (nullptr == add) {
      return false;
    }
    const auto append = [&](const ripple::v1::Group& group, std::string_view jpeg = {}) {
      if (0 > env->PushLocalFrame(4)) {
        return false;
      }
      const auto name = copy_bytes(env, group.name());
      const auto description = copy_bytes(env, group.description());
      const auto id_avatar = copy_bytes(env, group.avatar_file_id());
      const auto avatar = copy_bytes(env, jpeg);
      if (!env->ExceptionCheck()) {
        env->CallVoidMethod(output, add, group.group_id(), group.owner_id(), name, static_cast<jlong>(group.revision()), description, id_avatar, avatar);
      }
      env->PopLocalFrame(nullptr);
      return !env->ExceptionCheck();
    };
    if (reply.has_create_group()) {
      return append(reply.create_group().group());
    }
    if (reply.has_get_group()) {
      return append(reply.get_group().group(), reply.get_group().avatar_jpeg());
    }
    const auto settings = env->GetMethodID(type, "settings", "(Z[I)V");
    const auto& list = reply.list_groups();
    if (nullptr == settings) {
      return false;
    }
    const auto ids = env->NewIntArray(list.muted_group_ids_size());
    if (nullptr == ids) {
      return false;
    }
    if (0 < list.muted_group_ids_size()) {
      env->SetIntArrayRegion(ids, 0, list.muted_group_ids_size(), list.muted_group_ids().data());
    }
    env->CallVoidMethod(output, settings, static_cast<jboolean>(list.watching()), ids);
    if (env->ExceptionCheck()) {
      return false;
    }
    for (const auto& group : reply.list_groups().groups()) {
      if (!append(group)) {
        return false;
      }
    }
  } else if (reply.has_list_members()) {
    const auto add = env->GetMethodID(type, "addMember", "(I[B)V");
    if (nullptr == add) {
      return false;
    }
    for (const auto& member : reply.list_members().members()) {
      const auto name = copy_bytes(env, member.user().nickname());
      if (nullptr == name) {
        return false;
      }
      env->CallVoidMethod(output, add, member.user().user_id(), name);
      env->DeleteLocalRef(name);
      if (env->ExceptionCheck()) {
        return false;
      }
    }
  } else if (reply.has_get_history()) {
    const auto add = env->GetMethodID(type, "addMessage", "(JJI[B[B)V");
    if (nullptr == add) {
      return false;
    }
    for (const auto& message : reply.get_history().messages()) {
      const auto text = copy_bytes(env, message.body().text().text());
      if (nullptr == text) {
        return false;
      }
      const auto id = static_cast<jlong>(message.key().message_id());
      const auto operation = copy_bytes(env, message.client_message_id());
      if (nullptr == operation) {
        env->DeleteLocalRef(text);
        return false;
      }
      env->CallVoidMethod(output, add, id, static_cast<jlong>(message.created_at()), message.sender_id(), text, operation);
      env->DeleteLocalRef(operation);
      env->DeleteLocalRef(text);
      if (env->ExceptionCheck()) {
        return false;
      }
    }
    const auto next = env->GetMethodID(type, "next", "([BZ)V");
    const auto cursor = copy_bytes(env, reply.get_history().page().next_cursor());
    if (nullptr == next || nullptr == cursor) {
      return false;
    }
    env->CallVoidMethod(output, next, cursor, reply.get_history().has_newer());
  }
  return !env->ExceptionCheck();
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

FXN_RIPPLE_CLIENT(
  jint,
  nativeGroup,
  jlong handle,
  jint method,
  jint id,
  jbyteArray operation,
  jbyteArray text,
  jbyteArray cursor,
  jbyteArray description,
  jbyteArray avatar,
  jlong around,
  jlong after,
  jobject output
) {
  return run(handle, [&](ripple_client& instance) {
    const auto key = read_bytes(env, operation, 16);
    const auto content = read_bytes(env, text, ripple::message_text::kLimitBytes);
    const auto position = read_bytes(env, cursor, 128);
    if (nullptr == output || nullptr == description || nullptr == avatar || env->ExceptionCheck() ||
        1024 < env->GetArrayLength(description) || ripple::group_rpc::kLimitAvatar < env->GetArrayLength(avatar)) {
      return rpc_result::kInvalid;
    }
    const auto details = read_bytes(env, description, 1024);
    const auto jpeg = read_bytes(env, avatar, ripple::group_rpc::kLimitAvatar);
    ripple::v1::Request request;
    if (env->ExceptionCheck() || !ripple::group_rpc::prepare(request, method, id, key, content, position, details, jpeg)) {
      return rpc_result::kInvalid;
    }
    ripple::v1::Response reply;
    if (0 != around || 0 != after) {
      if (!request.has_get_history() || !position.empty() || 0 > around || 0 > after || (0 != around && 0 != after)) {
        return rpc_result::kInvalid;
      }
      if (0 < around) {
        request.mutable_get_history()->set_around_message_id(around);
      } else {
        request.mutable_get_history()->set_after_message_id(after);
      }
    }
    const auto result = instance.call_authenticated(request, reply);
    if (rpc_result::kOk != result) {
      return result;
    }
    if (!ripple::group_rpc::valid(reply, id, instance.id_user()) || !fill_group(env, output, reply)) {
      return rpc_result::kProtocol;
    }
    return rpc_result::kOk;
  });
}

FXN_RIPPLE_CLIENT(jboolean, nativeTakeInboxChange, jlong handle) {
  return client(handle)->take_inbox_change();
}

FXN_RIPPLE_CLIENT(
  jint,
  nativeDialogs,
  jlong handle,
  jint room,
  jlong revision,
  jbyteArray draft,
  jint mask,
  jint flags,
  jlong hidden_through,
  jobject output
) {
  return run(handle, [&](ripple_client& instance) {
    namespace wire = ripple::v1;
    constexpr int kDraftLimit = 16384;
    constexpr int kPinned = 1;
    constexpr int kMuted = 2;
    constexpr int kArchived = 4;
    const int viewer = instance.id_user();
    if (nullptr == output || 0 > revision || (nullptr != draft && kDraftLimit < env->GetArrayLength(draft))) {
      return rpc_result::kInvalid;
    }
    wire::Request request;
    auto* sync = request.mutable_sync_dialogs();
    if (0 == room) {
      sync->set_after_revision(revision);
    } else {
      auto* patch = sync->mutable_patch();
      patch->set_conversation_id(0 < room ? ripple::direct_rpc::conversation(viewer, room) : -static_cast<std::int64_t>(room));
      patch->set_expected_revision(revision);
      if (nullptr != draft) {
        patch->set_draft(read_bytes(env, draft, kDraftLimit));
        if (env->ExceptionCheck()) {
          return rpc_result::kIo;
        }
      }
      if (0 != (mask & kPinned)) {
        patch->set_pinned(0 != (flags & kPinned));
      }
      if (0 != (mask & kMuted)) {
        patch->set_muted(0 != (flags & kMuted));
      }
      if (0 != (mask & kArchived)) {
        patch->set_archived(0 != (flags & kArchived));
      }
      if (-1 <= hidden_through) {
        patch->set_hidden_through(hidden_through);
      }
    }
    wire::Response response;
    const auto result = instance.call_authenticated(request, response);
    if (rpc_result::kOk != result) {
      return result;
    }
    const auto& page = response.sync_dialogs();
    if (!response.has_sync_dialogs() || 16 < page.dialogs_size() || (0 != room && (1 != page.dialogs_size() || page.more())) ||
        (0 == room && (page.conflict() || (page.more() && page.dialogs().empty())))) {
      return rpc_result::kProtocol;
    }
    const auto type = env->GetObjectClass(output);
    if (nullptr == type) {
      return rpc_result::kIo;
    }
    const auto add = env->GetMethodID(type, "addDialog", "(IJ[BIJZZ)V");
    if (nullptr == add) {
      return rpc_result::kIo;
    }
    auto previous = revision;
    for (const auto& row : page.dialogs()) {
      const auto id = row.conversation_id();
      const int high = static_cast<int>(id >> 32);
      const int low = static_cast<int>(id);
      if (0 >= id || 0 >= low) {
        return rpc_result::kProtocol;
      }
      const int peer = 0 == high ? -low : (viewer == high ? low : high);
      if ((0 != high && id != ripple::direct_rpc::conversation(viewer, peer)) ||
          (0 != room && room != peer) || (0 == room && previous >= row.revision()) || -1 > row.hidden_through() || kDraftLimit < row.draft().size()) {
        return rpc_result::kProtocol;
      }
      previous = row.revision();
      const auto bytes = copy_bytes(env, row.draft());
      if (nullptr == bytes) {
        return rpc_result::kIo;
      }
      const int state = (row.pinned() ? kPinned : 0) | (row.muted() ? kMuted : 0) | (row.archived() ? kArchived : 0);
      env->CallVoidMethod(output, add, peer, static_cast<jlong>(row.revision()), bytes, state, static_cast<jlong>(row.hidden_through()), page.more(), page.conflict());
      env->DeleteLocalRef(bytes);
      if (env->ExceptionCheck()) {
        return rpc_result::kIo;
      }
    }
    return rpc_result::kOk;
  });
}

FXN_RIPPLE_CLIENT(
  jint,
  nativeDirect,
  jlong handle,
  jint method,
  jint peer,
  jbyteArray operation,
  jbyteArray text,
  jbyteArray cursor,
  jlongArray ids,
  jboolean everyone,
  jlong around,
  jlong after,
  jobject output
) {
  return run(handle, [&](ripple_client& instance) {
    namespace wire = ripple::v1;
    const auto key = read_bytes(env, operation, 16);
    const auto content = read_bytes(env, text, ripple::message_text::kLimitBytes);
    const auto position = read_bytes(env, cursor, 20);
    const auto messages = read_ids(env, ids);
    const int viewer = instance.id_user();
    wire::Request request;
    if (nullptr == output || nullptr == cursor || env->ExceptionCheck() || 20 < env->GetArrayLength(cursor) ||
        !ripple::direct_rpc::prepare(request, viewer, peer, method, key, content, position, messages, JNI_TRUE == everyone)) {
      return rpc_result::kInvalid;
    }
    wire::Response reply;
    if (0 != around || 0 != after) {
      if (!request.has_get_history() || !position.empty() || 0 > around || 0 > after || (0 != around && 0 != after)) {
        return rpc_result::kInvalid;
      }
      if (0 < around) {
        request.mutable_get_history()->set_around_message_id(around);
      } else {
        request.mutable_get_history()->set_after_message_id(after);
      }
    }
    const auto result = instance.call_authenticated(request, reply);
    if (rpc_result::kOk != result) {
      return result;
    }
    if (!ripple::direct_rpc::valid(reply, viewer, peer, messages)) {
      return rpc_result::kProtocol;
    }
    if (!reply.has_get_history() && !reply.has_list_conversations()) {
      return rpc_result::kOk;
    }
    const auto type = env->GetObjectClass(output);
    if (nullptr == type) {
      return rpc_result::kIo;
    }
    const auto add = env->GetMethodID(type, "add", "(IJILcom/roy/android/ripple/core/RippleClient$Message;)V");
    if (nullptr == add) {
      return rpc_result::kIo;
    }
    const auto type_message = env->FindClass("com/roy/android/ripple/core/RippleClient$Message");
    if (nullptr == type_message) {
      return rpc_result::kIo;
    }
    const auto constructor = env->GetMethodID(type_message, "<init>", "(JJI[B[BIIJJ[B[BZZ[B)V");
    if (nullptr == constructor) {
      return rpc_result::kIo;
    }
    const auto append = [&](int id, jlong revision, int unread, const wire::ChatMessage& message) {
      // Bound JNI locals even for a full page of multimedia messages.
      if (0 > env->PushLocalFrame(8)) {
        return false;
      }
      const auto item = make_message(env, type_message, constructor, message);
      if (nullptr != item) {
        env->CallVoidMethod(output, add, id, revision, unread, item);
      }
      const bool success = nullptr != item && !env->ExceptionCheck();
      env->PopLocalFrame(nullptr);
      return success;
    };
    for (const auto& row : reply.list_conversations().conversations()) {
      if (!append(row.user_id(), static_cast<jlong>(row.revision()), static_cast<int>(row.unread_count()), row.last_message())) {
        return rpc_result::kIo;
      }
    }
    if (reply.has_get_history()) {
      for (const auto& message : reply.get_history().messages()) {
        if (!append(peer, 0, 0, message)) {
          return rpc_result::kIo;
        }
      }
      const auto next = env->GetMethodID(type, "next", "([BZ)V");
      if (nullptr == next) {
        return rpc_result::kIo;
      }
      const auto token = copy_bytes(env, reply.get_history().page().next_cursor());
      if (nullptr == token) {
        return rpc_result::kIo;
      }
      env->CallVoidMethod(output, next, token, reply.get_history().has_newer());
    }
    return env->ExceptionCheck() ? rpc_result::kIo : rpc_result::kOk;
  });
}

FXN_RIPPLE_CLIENT(jint, nativeContacts, jlong handle, jint method, jlong id, jbyteArray operation, jboolean accept, jobject output) {
  return run(handle, [&](ripple_client& instance) {
    namespace wire = ripple::v1;
    wire::Request request;
    const auto key = read_bytes(env, operation, 16);
    if (nullptr == output || env->ExceptionCheck() || (wire::METHOD_LIST_CONTACTS != method && (!ripple::valid_uuid(key) || 0 >= id))) {
      return rpc_result::kInvalid;
    }
    constexpr int kLimitContacts = 129;
    if (wire::METHOD_LIST_CONTACTS == method) {
      request.mutable_list_contacts()->set_watch_changes(true);
      request.mutable_list_contacts()->mutable_pagination()->mutable_page()->set_limit(kLimitContacts);
    } else if (wire::METHOD_REQUEST_CONTACT == method && std::numeric_limits<jint>::max() >= id) {
      auto* input = request.mutable_request_contact();
      input->set_operation_id(key);
      input->set_target_id(static_cast<int>(id));
    } else if (wire::METHOD_DECIDE_CONTACT == method) {
      auto* input = request.mutable_decide_contact();
      input->set_operation_id(key);
      input->set_application_id(id);
      input->set_accept(accept);
    } else {
      return rpc_result::kInvalid;
    }
    wire::Response reply;
    const auto result = instance.call_authenticated(request, reply);
    if (rpc_result::kOk != result) {
      return result;
    }
    const int viewer = instance.id_user();
    if (reply.has_request_contact()) {
      const auto& contact = reply.request_contact().contact();
      return viewer == contact.applicant_id() && id == contact.target_id() && 0 < contact.application_id() &&
        wire::CONTACT_STATE_PENDING == contact.state() ? rpc_result::kOk : rpc_result::kProtocol;
    }
    if (reply.has_decide_contact()) {
      const auto& contact = reply.decide_contact().contact();
      const auto expected = accept ? wire::CONTACT_STATE_ACCEPTED : wire::CONTACT_STATE_REJECTED;
      return id == contact.application_id() && viewer == contact.target_id() && expected == contact.state() ? rpc_result::kOk : rpc_result::kProtocol;
    }
    const auto& list = reply.list_contacts();
    if (list.page().has_more() || kLimitContacts < list.contacts_size()) {
      return rpc_result::kProtocol;
    }
    const auto type = env->GetObjectClass(output);
    const auto add = nullptr == type ? nullptr : env->GetMethodID(type, "add", "(JLcom/roy/android/ripple/core/RippleClient$Profile;ZZ)V");
    if (nullptr == add) {
      return rpc_result::kProtocol;
    }
    for (const auto& contact : list.contacts()) {
      const bool incoming = viewer == contact.target_id();
      const bool pending = wire::CONTACT_STATE_PENDING == contact.state();
      const int peer = incoming ? contact.applicant_id() : contact.target_id();
      if ((!incoming && viewer != contact.applicant_id()) || viewer == peer || 0 >= peer || peer != contact.peer().user_id() ||
          (!pending && wire::CONTACT_STATE_ACCEPTED != contact.state()) || 0 >= contact.application_id() || 128 < contact.peer().nickname().size()) {
        return rpc_result::kProtocol;
      }
      if (0 > env->PushLocalFrame(8)) {
        return rpc_result::kProtocol;
      }
      const auto profile = make_profile(env, contact.peer());
      if (nullptr != profile) {
        const auto application = static_cast<jlong>(contact.application_id());
        env->CallVoidMethod(output, add, application, profile, static_cast<jboolean>(incoming), static_cast<jboolean>(pending));
      }
      env->PopLocalFrame(nullptr);
      if (nullptr == profile) {
        return rpc_result::kProtocol;
      }
      if (env->ExceptionCheck()) {
        return rpc_result::kProtocol;
      }
    }
    return rpc_result::kOk;
  });
}

FXN_RIPPLE_CLIENT(jint, nativeOpen, jlongArray connection, jbyteArray ip, jint port, jbyteArray pem_ca, jbyteArray id_device) {
  try {
    const auto address = read_bytes(env, ip, 15);
    const auto pem = read_bytes(env, pem_ca, ripple::kLimitPemBytes);
    const auto id = read_bytes(env, id_device, 16);
    if (address.empty() || pem.empty() || id.empty() || 1 > port || 65535 < port) {
      return static_cast<jint>(rpc_result::kInvalid);
    }
    auto instance = std::make_unique<ripple_client>();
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

FXN_RIPPLE_CLIENT(jboolean, nativeValidEmail, jbyteArray address) {
  try {
    return ripple::login_identity::valid_recipient(read_bytes(env, address, ripple::login_identity::kLimitEmailBytes));
  } catch (...) {
    return JNI_FALSE;
  }
}

FXN_RIPPLE_CLIENT(jint, nativeRequestCode, jlong handle, jbyteArray address, jbyteArray id_operation) {
  return run(handle, [&](ripple_client& instance) {
    return instance.request_code(read_bytes(env, address, ripple::login_identity::kLimitEmailBytes), read_bytes(env, id_operation, 16));
  });
}

FXN_RIPPLE_CLIENT(jbyteArray, nativeChallengeId, jlong handle) {
  return copy_bytes(env, client(handle)->id_challenge());
}

FXN_RIPPLE_CLIENT(jlong, nativeResendAfterMs, jlong handle) {
  return client(handle)->resend_after_ms();
}

FXN_RIPPLE_CLIENT(jint, nativeRegister, jlong handle, jbyteArray address, jbyteArray code, jbyteArray id_challenge, jbyteArray id_operation, jbyteArray password) {
  return run(handle, [&](ripple_client& instance) {
    return instance.register_account(
      read_bytes(env, address, ripple::login_identity::kLimitEmailBytes), read_bytes(env, code, 6), read_bytes(env, id_challenge, 16),
      read_bytes(env, id_operation, 16), read_bytes(env, password, 512)
    );
  });
}

FXN_RIPPLE_CLIENT(jint, nativePasswordLogin, jlong handle, jbyteArray address, jbyteArray password) {
  return run(handle, [&](ripple_client& instance) {
    return instance.password_login(read_bytes(env, address, ripple::login_identity::kLimitEmailBytes), read_bytes(env, password, 512));
  });
}

FXN_RIPPLE_CLIENT(jint, nativeResume, jlong handle, jbyteArray token_access) {
  return run(handle, [&](ripple_client& instance) {
    return instance.resume(read_bytes(env, token_access, ripple_client::kSizeTokenBytes));
  });
}

FXN_RIPPLE_CLIENT(jint, nativeRefresh, jlong handle, jbyteArray token_refresh, jbyteArray id_operation) {
  return run(handle, [&](ripple_client& instance) {
    return instance.refresh(read_bytes(env, token_refresh, ripple_client::kSizeTokenBytes), read_bytes(env, id_operation, 16));
  });
}

FXN_RIPPLE_CLIENT(
  jint,
  nativeSendMedia,
  jlong handle,
  jint peer,
  jbyteArray id_message,
  jbyteArray data,
  jbyteArray type_mime,
  jint width,
  jint height,
  jlong duration_ms
) {
  return run(handle, [&](ripple_client& instance) {
    const auto id = read_bytes(env, id_message, 16);
    const auto mime = read_bytes(env, type_mime, 32);
    const auto bytes = read_bytes(env, data, media_transfer::kLimitBytes);
    return instance.send_media(peer, id, bytes, mime, width, height, duration_ms);
  });
}

FXN_RIPPLE_CLIENT(jboolean, nativeSupportsProfiles, jlong handle) {
  return client(handle)->supports_profiles();
}

FXN_RIPPLE_CLIENT(jint, nativeFindUser, jlong handle, jint id_user) {
  return run(handle, [id_user](ripple_client& instance) {
    return instance.find_user(id_user);
  });
}

FXN_RIPPLE_CLIENT(jint, nativeUpdateProfile, jlong handle, jbyteArray id_operation, jbyteArray nickname, jbyteArray avatar) {
  return run(handle, [&](ripple_client& instance) {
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

FXN_RIPPLE_CLIENT(jobject, nativeProfile, jlong handle) {
  return make_profile(env, client(handle)->profile());
}

FXN_RIPPLE_CLIENT(jint, nativeDownload, jlong handle, jint peer, jlong id_message, jint id_user, jbyteArray id_file, jbyteArray digest, jbyteArray data) {
  return run(handle, [&](ripple_client& instance) {
    if (nullptr == data || (0 == id_user) == (0 == id_message)) {
      return rpc_result::kInvalid;
    }
    const auto size = env->GetArrayLength(data);
    const auto id = read_bytes(env, id_file, 16);
    const auto sha256 = read_bytes(env, digest, media_transfer::kSizeDigest);
    std::string bytes;
    const auto result = 0 == id_user
      ? instance.download(peer, id_message, id, sha256, size, bytes)
      : instance.download_avatar(id_user, id, sha256, size, bytes);
    if (rpc_result::kOk == result) {
      env->SetByteArrayRegion(data, 0, size, reinterpret_cast<const jbyte*>(bytes.data()));
    }
    return result;
  });
}

FXN_RIPPLE_CLIENT(void, nativeCancelTransfer, jlong handle) {
  client(handle)->cancel_transfer();
}

FXN_RIPPLE_CLIENT(jint, nativePoll, jlong handle, jlong after) {
  return run(handle, [after](ripple_client& instance) {
    return instance.poll(after);
  });
}

FXN_RIPPLE_CLIENT(jint, nativeAwaitUpdates, jlong handle, jlong after, jint timeout_ms) {
  return run(handle, [after, timeout_ms](ripple_client& instance) {
    return instance.await_updates(after, timeout_ms);
  });
}

FXN_RIPPLE_CLIENT(void, nativeWake, jlong handle) {
  client(handle)->wake();
}

FXN_RIPPLE_CLIENT(jint, nativeLogout, jlong handle) {
  return run(handle, [](ripple_client& instance) {
    return instance.logout();
  });
}

FXN_RIPPLE_CLIENT(jint, nativeUserId, jlong handle) {
  return client(handle)->id_user();
}

FXN_RIPPLE_CLIENT(jbyteArray, nativeToken, jlong handle, jboolean refresh) {
  return copy_bytes(env, client(handle)->token(refresh));
}

FXN_RIPPLE_CLIENT(jboolean, nativeTakeGroupChange, jlong handle) {
  return client(handle)->take_group_change();
}

FXN_RIPPLE_CLIENT(void, nativeClose, jlong handle) {
  delete client(handle);
}
