#pragma once

#include <cstdint>

#include <vector>

#include "login_identity.h"
#include "pb/sync.pb.h"

namespace ripple::chat_sync {

inline constexpr auto kIdChat = (static_cast<std::int64_t>(login_identity::kIdBob) << 32) | login_identity::kIdAlice;
inline constexpr int kSizeBatch = 64;
inline constexpr int kLimitIds = 256;

bool valid_ids(const std::vector<std::int64_t>& ids);
bool valid_read_reply(const v1::ReportReadResponse& reply, const std::vector<std::int64_t>& ids, int id_user);
bool valid_delete_reply(const v1::DeleteMessagesResponse& reply, const std::vector<std::int64_t>& ids);
bool valid_metadata(const v1::GetUpdatesResponse& batch, std::int64_t after, int id_user, bool message_events);

}
