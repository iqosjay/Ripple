#include "chat_sync.h"

#include <limits>
#include <set>

namespace ripple::chat_sync {
namespace {

bool valid_key(const v1::MessageKey& key) {
  return kIdChat == key.conversation_id() && 0 < key.message_id();
}

bool valid_receipt(const v1::Receipt& receipt) {
  if (!valid_key(receipt.key()) || login_identity::demo_email(receipt.user_id()).empty()) {
    return false;
  }
  if (receipt.has_delivered_at() && 0 >= receipt.delivered_at()) {
    return false;
  }
  return !receipt.has_read_at() || (receipt.has_delivered_at() && receipt.delivered_at() <= receipt.read_at());
}

bool valid_summary(const v1::ReceiptSummary& summary) {
  return 1 == summary.recipients() && summary.recipients() >= summary.delivered() && summary.delivered() >= summary.read();
}

bool valid_message(const v1::ChatMessage& message, int id_user, bool message_events) {
  if (!valid_key(message.key()) || 0 >= message.created_at() || login_identity::demo_email(message.sender_id()).empty()) {
    return false;
  }
  if (!message_events) {
    return !message.has_author_summary() && !message.has_my_receipt();
  }
  if (id_user == message.sender_id()) {
    return !message.has_my_receipt() && valid_summary(message.author_summary());
  }
  const auto& receipt = message.my_receipt();
  return !message.has_author_summary() && valid_receipt(receipt) && id_user == receipt.user_id() && message.key().message_id() == receipt.key().message_id();
}

bool valid_event(const v1::SyncEvent& event, int id_user, bool message_events) {
  if (event.has_message()) {
    return valid_message(event.message(), id_user, message_events);
  }
  if (!message_events) {
    return false;
  }
  if (event.has_receipt()) {
    const auto& change = event.receipt();
    const auto& receipt = change.receipt();
    if (!valid_receipt(receipt) || !receipt.has_delivered_at()) {
      return false;
    }
    if (id_user == receipt.user_id()) {
      return !change.has_author_summary();
    }
    const auto& summary = change.author_summary();
    return valid_summary(summary) && 1 == summary.delivered() && (1 == summary.read()) == receipt.has_read_at();
  }
  if (event.has_deleted()) {
    const auto& deleted = event.deleted();
    if (kIdChat != deleted.conversation_id() || kLimitIds < deleted.message_ids_size()) {
      return false;
    }
    const auto& ids = deleted.message_ids();
    return valid_ids(std::vector<std::int64_t>(ids.begin(), ids.end()));
  }
  // Unknown updates cannot safely advance the account cursor.
  return event.has_suppressed();
}

}

bool valid_ids(const std::vector<std::int64_t>& ids) {
  if (ids.empty() || kLimitIds < ids.size()) {
    return false;
  }
  const std::set<std::int64_t> unique(ids.begin(), ids.end());
  return ids.size() == unique.size() && 0 < *unique.begin();
}

bool valid_read_reply(const v1::ReportReadResponse& reply, const std::vector<std::int64_t>& ids, int id_user) {
  if (static_cast<int>(ids.size()) != reply.receipts_size()) {
    return false;
  }
  std::set<std::int64_t> expected(ids.begin(), ids.end());
  for (const auto& receipt : reply.receipts()) {
    if (!valid_receipt(receipt) || !receipt.has_read_at() || id_user != receipt.user_id() || 0 == expected.erase(receipt.key().message_id())) {
      return false;
    }
  }
  return expected.empty();
}

bool valid_delete_reply(const v1::DeleteMessagesResponse& reply, const std::vector<std::int64_t>& ids) {
  if (static_cast<int>(ids.size()) != reply.deleted_message_ids_size()) {
    return false;
  }
  std::set<std::int64_t> expected(ids.begin(), ids.end());
  for (const auto id : reply.deleted_message_ids()) {
    if (0 == expected.erase(id)) {
      return false;
    }
  }
  return expected.empty();
}

bool valid_metadata(const v1::GetUpdatesResponse& batch, std::int64_t after, int id_user, bool message_events) {
  if (0 > after || kSizeBatch < batch.events_size() || (batch.has_more() && 0 == batch.events_size()) ||
      (0 != batch.events_size() && login_identity::demo_email(id_user).empty())) {
    return false;
  }
  auto cursor = after;
  for (const auto& event : batch.events()) {
    if (std::numeric_limits<std::int64_t>::max() == cursor || cursor + 1 != event.sync_seq() || !valid_event(event, id_user, message_events)) {
      return false;
    }
    ++cursor;
  }
  // Legacy servers advertise the end of the log instead of the end of this batch.
  return !message_events && batch.has_more() ? cursor < batch.through_seq() : cursor == batch.through_seq();
}

}
