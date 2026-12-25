#pragma once

#include <string_view>

namespace ripple::message_text {

inline constexpr int kLimitBytes = 4096;
inline constexpr int kLimitNicknameBytes = 128;

bool valid(std::string_view text);
bool valid_nickname(std::string_view name);
bool valid_group_description(std::string_view text);

}
