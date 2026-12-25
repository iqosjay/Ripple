#pragma once

#include <string_view>

namespace ripple {

inline bool valid_uuid(std::string_view value) {
  return 16 == value.size() && 0x40 == (value[6] & 0xf0) && 0x80 == (value[8] & 0xc0);
}

}
