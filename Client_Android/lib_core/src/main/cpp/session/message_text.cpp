#include "message_text.h"

#include <cstdint>

#include <utf8_validity.h>

namespace ripple::message_text {
namespace {

// utf8_range has already checked the sequence lengths, including truncated and overlong encodings.
std::uint32_t next_code_point(std::string_view& text) {
  const auto first = static_cast<unsigned char>(text.front());
  text.remove_prefix(1);
  if (0x80 > first) {
    return first;
  }
  const int count = 0xe0 > first ? 1 : 0xf0 > first ? 2 : 3;
  std::uint32_t code = first & (0x3f >> count);
  for (int index = 0; index < count; ++index) {
    code = (code << 6) | (text[index] & 0x3f);
  }
  text.remove_prefix(count);
  return code;
}

// Match Rust's Unicode White_Space set after the control-character check, independent of the device locale.
bool whitespace(std::uint32_t code) {
  return '\n' == code || ' ' == code || 0xa0 == code || 0x1680 == code || (0x2000 <= code && 0x200a >= code) ||
         0x2028 == code || 0x2029 == code || 0x202f == code || 0x205f == code || 0x3000 == code;
}

}

bool valid(std::string_view text) {
  if (text.empty() || kLimitBytes < text.size() || !utf8_range::IsStructurallyValid(text)) {
    return false;
  }
  bool visible = false;
  while (!text.empty()) {
    const auto code = next_code_point(text);
    if (('\n' != code && 0x20 > code) || (0x7f <= code && 0x9f >= code)) {
      return false;
    }
    visible = visible || !whitespace(code);
  }
  return visible;
}

bool valid_group_description(std::string_view text) {
  if (text.empty()) {
    return true;
  }
  if (1024 < text.size() || !valid(text)) {
    return false;
  }
  int count = 0;
  while (!text.empty()) {
    const auto code = next_code_point(text);
    if (256 < ++count || 0x061c == code || 0x200e == code || 0x200f == code || (0x2028 <= code && 0x202e >= code) || (0x2066 <= code && 0x206f >= code)) {
      return false;
    }
  }
  return true;
}

bool valid_nickname(std::string_view name) {
  if (name.empty() || kLimitNicknameBytes < name.size() || !utf8_range::IsStructurallyValid(name)) {
    return false;
  }
  int count = 0;
  while (!name.empty()) {
    const auto code = next_code_point(name);
    if (32 < ++count || 0x20 > code || (0x7f <= code && 0x9f >= code) || 0x061c == code || 0x200e == code || 0x200f == code ||
        (0x2028 <= code && 0x202e >= code) || (0x2066 <= code && 0x206f >= code) || (whitespace(code) && (1 == count || name.empty()))) {
      return false;
    }
  }
  return true;
}

}
