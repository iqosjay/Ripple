#pragma once

#include <string_view>

#include "pb/frame.pb.h"

namespace ripple::group_rpc {

inline constexpr int kLimitAvatar = 256 * 1024;

bool prepare(
  v1::Request& request,
  int method,
  int id,
  std::string_view operation,
  std::string_view text,
  std::string_view cursor,
  std::string_view description = {},
  std::string_view avatar = {}
);
bool valid(const v1::Response& response, int id, int viewer);

}
