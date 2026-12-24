#pragma once

#include <string_view>

namespace ripple {

inline constexpr int kLengthDebugPassword = 6;

// The caller owns the input buffer and clears it after verification.
bool verify_debug_password(std::string_view input) noexcept;

}
