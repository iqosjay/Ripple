#pragma once

#include <string_view>

namespace ripple::login_identity {

inline constexpr int kIdAlice = 1001;
inline constexpr int kIdBob = 1002;
inline constexpr int kLimitEmailBytes = 254;

std::string_view demo_email(int id_user);
bool valid_recipient(std::string_view address);
bool valid_account(int id_user, std::string_view address, std::string_view expected);

}
