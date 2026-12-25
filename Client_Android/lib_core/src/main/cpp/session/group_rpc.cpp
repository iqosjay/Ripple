#include "group_rpc.h"

#include <cstdint>

#include <unordered_set>

#include "message_text.h"
#include "transport/uuid.h"

namespace ripple::group_rpc {
namespace {

constexpr int kLimitGroups = 64;
constexpr int kLimitMembers = 128;
constexpr int kLimitHistory = 40;

bool valid_group(const v1::Group& group) {
  return 0 < group.group_id() && 0 < group.owner_id() && 0 < group.revision() && !group.dissolved() &&
    v1::JOIN_POLICY_OPEN == group.join_policy() && message_text::valid_nickname(group.name()) && message_text::valid_group_description(group.description()) &&
    (group.avatar_file_id().empty() || valid_uuid(group.avatar_file_id()));
}

}

bool prepare(
  v1::Request& request,
  int method,
  int id,
  std::string_view operation,
  std::string_view text,
  std::string_view cursor,
  std::string_view description,
  std::string_view avatar
) {
  if (v1::METHOD_CREATE_GROUP != method && (!description.empty() || !avatar.empty())) {
    return false;
  }
  if (v1::METHOD_LIST_GROUPS == method) {
    request.mutable_list_groups()->set_watch_changes(true);
    request.mutable_list_groups()->mutable_pagination()->mutable_page()->set_limit(kLimitGroups);
    return true;
  }
  if (v1::METHOD_CREATE_GROUP != method && 0 >= id) {
    return false;
  }
  if (v1::METHOD_GET_GROUP == method) {
    auto* input = request.mutable_get_group();
    input->set_group_id(id);
    input->set_include_avatar(true);
    return true;
  }
  if (v1::METHOD_LIST_MEMBERS == method) {
    auto* members = request.mutable_list_members();
    members->set_group_id(id);
    members->mutable_page()->set_limit(kLimitMembers);
    return true;
  }
  if (v1::METHOD_GET_HISTORY == method) {
    auto* input = request.mutable_get_history();
    input->set_conversation_id(id);
    auto* page = input->mutable_pagination()->mutable_page();
    page->set_limit(kLimitHistory);
    page->set_cursor(cursor.data(), cursor.size());
    return true;
  }
  if (!valid_uuid(operation)) {
    return false;
  }
  switch (method) {
    case v1::METHOD_CREATE_GROUP: {
      if (0 != id || !message_text::valid_group_description(description) || kLimitAvatar < avatar.size()) {
        return false;
      }
      auto* input = request.mutable_create_group();
      if (!description.empty()) {
        input->set_description(description.data(), description.size());
      }
      if (!avatar.empty()) {
        input->set_avatar_jpeg(avatar.data(), avatar.size());
      }
      input->set_operation_id(operation.data(), operation.size());
      input->set_name(text.data(), text.size());
      input->set_join_policy(v1::JOIN_POLICY_OPEN);
      return message_text::valid_nickname(text);
    }
    case v1::METHOD_JOIN_GROUP: {
      auto* input = request.mutable_join_group();
      input->set_operation_id(operation.data(), operation.size());
      input->set_group_id(id);
      return true;
    }
    case v1::METHOD_LEAVE_GROUP: {
      auto* input = request.mutable_leave_group();
      input->set_operation_id(operation.data(), operation.size());
      input->set_group_id(id);
      return true;
    }
    case v1::METHOD_DISSOLVE_GROUP: {
      auto* input = request.mutable_dissolve_group();
      input->set_operation_id(operation.data(), operation.size());
      input->set_group_id(id);
      return true;
    }
    case v1::METHOD_SET_MUTE: {
      auto* input = request.mutable_set_mute();
      input->set_operation_id(operation.data(), operation.size());
      input->set_conversation_id(id);
      input->set_muted("1" == text);
      return "1" == text || "0" == text;
    }
    case v1::METHOD_SEND_MESSAGE: {
      auto* input = request.mutable_send_message();
      input->set_client_message_id(operation.data(), operation.size());
      input->set_conversation_id(id);
      input->mutable_body()->mutable_text()->set_text(text.data(), text.size());
      return message_text::valid(text);
    }
    default:
      return false;
  }
}

bool valid(const v1::Response& response, int id, int viewer) {
  std::unordered_set<int> seen;
  if (response.has_get_group()) {
    const auto& output = response.get_group();
    return id == output.group().group_id() && valid_group(output.group()) && kLimitAvatar >= output.avatar_jpeg().size() &&
      output.group().avatar_file_id().empty() == output.avatar_jpeg().empty();
  }
  if (response.has_list_groups()) {
    const auto& list = response.list_groups();
    if (kLimitGroups < list.groups_size() || list.page().has_more()) {
      return false;
    }
    for (const auto& group : list.groups()) {
      if (!valid_group(group) || !seen.insert(group.group_id()).second) {
        return false;
      }
    }
    for (const auto muted : list.muted_group_ids()) {
      if (0 == seen.erase(muted)) {
        return false;
      }
    }
    return true;
  }
  if (response.has_list_members()) {
    const auto& list = response.list_members();
    if (kLimitMembers < list.members_size() || list.page().has_more()) {
      return false;
    }
    for (const auto& member : list.members()) {
      if (0 >= member.user().user_id() || 128 < member.user().nickname().size() || !seen.insert(member.user().user_id()).second) {
        return false;
      }
    }
    return seen.end() != seen.find(viewer);
  }
  if (response.has_get_history()) {
    const auto& list = response.get_history();
    const auto& page = list.page();
    if (kLimitHistory < list.messages_size() || 128 < page.next_cursor().size() || page.has_more() != !page.next_cursor().empty() ||
        (page.has_more() && 0 == list.messages_size())) {
      return false;
    }
    std::int64_t last = 0;
    for (const auto& message : list.messages()) {
      if (id != message.key().conversation_id() || last >= message.key().message_id() || 0 >= message.sender_id() || 0 >= message.created_at() ||
          !message_text::valid(message.body().text().text()) || !valid_uuid(message.client_message_id())) {
        return false;
      }
      last = message.key().message_id();
    }
    return true;
  }
  if (response.has_create_group()) {
    const auto& group = response.create_group().group();
    return viewer == group.owner_id() && valid_group(group);
  }
  if (response.has_join_group()) {
    const auto& application = response.join_group().application();
    return v1::JOIN_STATE_ACCEPTED == application.state() && id == application.group_id() && viewer == application.applicant().user_id();
  }
  if (response.has_send_message()) {
    const auto& key = response.send_message().key();
    return id == key.conversation_id() && 0 < key.message_id() && 0 < response.send_message().created_at();
  }
  if (response.has_set_mute()) {
    return id == response.set_mute().conversation().group_id();
  }
  return response.has_leave_group() || response.has_dissolve_group();
}

}
