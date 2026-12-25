#pragma once

#include <cstdint>
#include <string_view>
#include <vector>

#include "pb/frame.pb.h"

namespace ripple::direct_rpc {

std::int64_t conversation(int viewer, int peer);

bool prepare(
  v1::Request& request,
  int viewer,
  int peer,
  int method,
  std::string_view operation,
  std::string_view text,
  std::string_view cursor,
  const std::vector<std::int64_t>& ids,
  bool everyone
);
bool valid(const v1::Response& reply, int viewer, int peer, const std::vector<std::int64_t>& ids);

}
