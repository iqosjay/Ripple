#include "direct_rpc.h"

#include <algorithm>
#include <limits>
#include <unordered_set>

#include "chat_sync.h"
#include "media_transfer.h"
#include "message_text.h"
#include "transport/uuid.h"

namespace ripple::direct_rpc {

std::int64_t conversation(int viewer, int peer) {
  if (0 >= viewer || 0 >= peer || viewer == peer) {
    return 0;
  }
  return (static_cast<std::int64_t>(std::max(viewer, peer)) << 32) | std::min(viewer, peer);
}

namespace {

constexpr int kLimitFriends = 129;
constexpr int kLimitHistory = 64;

bool valid_message(const v1::ChatMessage& entry, int viewer, int peer) {
  const auto id = conversation(viewer, peer);
  if (0 == id || id != entry.key().conversation_id() || 0 >= entry.key().message_id() || 0 >= entry.created_at() ||
      !valid_uuid(entry.client_message_id())) {
    return false;
  }
  const auto& body = entry.body();
  if (body.has_text()) {
    if (!message_text::valid(body.text().text()) || 0 != body.text().mentions_size()) {
      return false;
    }
  } else if (!media_transfer::valid(body)) {
    return false;
  }
  if (entry.sender_id() == viewer) {
    const auto& summary = entry.author_summary();
    return !entry.has_my_receipt() && 1 == summary.recipients() && 1 >= summary.delivered() && summary.delivered() >= summary.read();
  }
  const auto& receipt = entry.my_receipt();
  return entry.sender_id() == peer && !entry.has_author_summary() && viewer == receipt.user_id() && id == receipt.key().conversation_id() &&
    entry.key().message_id() == receipt.key().message_id();
}

}

bool prepare(
  v1::Request& request,
  int viewer,
  int peer,
  int method,
  std::string_view operation,
  std::string_view text,
  std::string_view cursor,
  const std::vector<std::int64_t>& ids,
  bool everyone
) {
  if (v1::METHOD_LIST_CONVERSATIONS == method && 0 == peer) {
    request.mutable_list_conversations()->mutable_pagination()->mutable_page()->set_limit(kLimitFriends);
    return true;
  }
  const auto id = conversation(viewer, peer);
  if (0 == id) {
    return false;
  }
  if (v1::METHOD_GET_HISTORY == method && (cursor.empty() || 20 == cursor.size())) {
    auto* input = request.mutable_get_history();
    input->set_include_media(true);
    input->set_conversation_id(id);
    auto* page = input->mutable_pagination()->mutable_page();
    page->set_limit(kLimitHistory);
    page->set_cursor(cursor.data(), cursor.size());
    return true;
  }
  if (v1::METHOD_SEND_MESSAGE == method && valid_uuid(operation) && message_text::valid(text)) {
    auto* input = request.mutable_send_message();
    input->set_conversation_id(id);
    input->set_client_message_id(operation.data(), operation.size());
    input->mutable_body()->mutable_text()->set_text(text.data(), text.size());
    return true;
  }
  if (!chat_sync::valid_ids(ids)) {
    return false;
  }
  if (v1::METHOD_REPORT_READ == method) {
    auto* input = request.mutable_report_read();
    input->set_conversation_id(id);
    input->mutable_message_ids()->Assign(ids.begin(), ids.end());
    return true;
  }
  if (v1::METHOD_CLEAR_PRIVATE_HISTORY == method && everyone && 1 == ids.size() && valid_uuid(operation)) {
    auto* input = request.mutable_clear_private_history();
    input->set_conversation_id(id);
    input->set_operation_id(operation.data(), operation.size());
    input->set_through_message_id(ids.front());
    return true;
  }
  if (v1::METHOD_DELETE_MESSAGES == method && valid_uuid(operation)) {
    auto* input = request.mutable_delete_messages();
    input->set_conversation_id(id);
    input->set_operation_id(operation.data(), operation.size());
    input->mutable_message_ids()->Assign(ids.begin(), ids.end());
    input->set_for_everyone(everyone);
    return true;
  }
  return false;
}

bool valid(const v1::Response& reply, int viewer, int peer, const std::vector<std::int64_t>& ids) {
  if (reply.has_list_conversations()) {
    const auto& list = reply.list_conversations();
    if (list.page().has_more() || kLimitFriends < list.conversations_size()) {
      return false;
    }
    std::unordered_set<int> seen;
    for (const auto& row : list.conversations()) {
      if (v1::CONVERSATION_TYPE_PRIVATE != row.type() || !seen.insert(row.user_id()).second || 0 >= row.revision() ||
          row.unread_count() > std::numeric_limits<int>::max() || !valid_message(row.last_message(), viewer, row.user_id()) ||
          row.conversation_id() != row.last_message().key().conversation_id() || row.last_visible_message_id() != row.last_message().key().message_id()) {
        return false;
      }
    }
    return true;
  }
  const auto id = conversation(viewer, peer);
  if (0 == id) {
    return false;
  }
  if (reply.has_get_history()) {
    const auto& history = reply.get_history();
    const auto& page = history.page();
    if (kLimitHistory < history.messages_size() || (page.has_more() ? 20 != page.next_cursor().size() || history.messages().empty() : !page.next_cursor().empty())) {
      return false;
    }
    std::int64_t previous = 0;
    for (const auto& entry : history.messages()) {
      if (!valid_message(entry, viewer, peer) || previous >= entry.key().message_id()) {
        return false;
      }
      previous = entry.key().message_id();
    }
    return true;
  }
  if (reply.has_send_message()) {
    const auto& sent = reply.send_message();
    return id == sent.key().conversation_id() && 0 < sent.key().message_id() && 0 < sent.created_at();
  }
  if (reply.has_report_read()) {
    std::unordered_set<std::int64_t> expected(ids.begin(), ids.end());
    for (const auto& receipt : reply.report_read().receipts()) {
      if (id != receipt.key().conversation_id() || viewer != receipt.user_id() || !receipt.has_read_at() || 0 == expected.erase(receipt.key().message_id())) {
        return false;
      }
    }
    return expected.empty();
  }
  if (reply.has_clear_private_history()) {
    const auto& cleared = reply.clear_private_history();
    return 1 == ids.size() && conversation(viewer, peer) == cleared.conversation_id() && ids.front() == cleared.through_message_id();
  }
  return reply.has_delete_messages() && chat_sync::valid_delete_reply(reply.delete_messages(), ids);
}

}
