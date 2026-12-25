#pragma once

#include <string_view>

#include "pb/frame.pb.h"

namespace ripple::group_rpc {

bool prepare(v1::Request& request, int method, int id, std::string_view operation, std::string_view text, std::string_view cursor);
bool valid(const v1::Response& response, int id, int viewer);

}
