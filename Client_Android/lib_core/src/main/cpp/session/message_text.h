#pragma once

#include <string_view>

namespace ripple::message_text {

inline constexpr int kLimitBytes = 4096;

bool valid(std::string_view text);

}
