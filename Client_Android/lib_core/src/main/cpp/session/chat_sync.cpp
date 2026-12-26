#include "chat_sync.h"

#include <set>

namespace ripple::chat_sync {

bool valid_ids(const std::vector<std::int64_t>& ids) {
  if (ids.empty() || kLimitIds < ids.size()) {
    return false;
  }
  const std::set<std::int64_t> unique(ids.begin(), ids.end());
  return ids.size() == unique.size() && 0 < *unique.begin();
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

}
