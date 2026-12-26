#pragma once

#include <string_view>

namespace ripple::login_identity {

inline constexpr int kLimitEmailBytes = 254;

bool valid_recipient(std::string_view address);
bool valid_account(int id_user, std::string_view address, std::string_view expected);

}
