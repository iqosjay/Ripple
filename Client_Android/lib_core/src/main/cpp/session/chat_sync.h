#pragma once

#include <cstdint>

#include <vector>

#include "pb/sync.pb.h"

namespace ripple::chat_sync {

inline constexpr int kLimitIds = 256;

bool valid_ids(const std::vector<std::int64_t>& ids);
bool valid_delete_reply(const v1::DeleteMessagesResponse& reply, const std::vector<std::int64_t>& ids);

}
