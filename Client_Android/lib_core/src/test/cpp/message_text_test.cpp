#include "message_text_test.h"

#include <cstdio>
#include <cstdlib>

#include <string>

#include "session/message_text.h"

namespace ripple::test {
namespace {

void require(bool condition, const char* reason) {
  if (!condition) {
    std::fprintf(stderr, "Message text check failed: %s\n", reason);
    std::exit(EXIT_FAILURE);
  }
}

}

void check_message_text() {
  using message_text::valid;
  require(valid(u8"\n\u6d9f\u97f3\n\n\U0001f30a\n"), "Unicode multiline");
  require(!valid("") && !valid("\n \n") && !valid(u8"\u00a0\n\u2003\u3000"), "blank input");
  require(!valid("x\r\ny") && !valid("x\x7f") && !valid("x\xc2\x9b"), "CRLF, DEL and C1 controls");
  require(!valid("x\x80") && !valid("x\xc0\x8a") && !valid("x\xf0\x9f"), "invalid UTF-8");
  for (int byte = 0; 0x20 > byte; ++byte) {
    std::string text("x");
    text.push_back(static_cast<char>(byte));
    require(('\n' == byte) == valid(text), "C0 control policy");
  }
  std::string boundary(4091, 'a');
  boundary.append(u8"\n\U0001f30a");
  require(valid(boundary), "4096-byte input");
  boundary.push_back('\n');
  require(!valid(boundary), "4097-byte input");
  using message_text::valid_nickname;
  require(valid_nickname(u8"\u6d9f\u97f3 \U0001f30a"), "Unicode nickname");
  require(!valid_nickname("a\nb") && !valid_nickname(u8"a\u202eb") && !valid_nickname(u8"a\u206f"), "nickname controls");
  require(!valid_nickname(" a") && !valid_nickname(u8"a\u3000") && !valid_nickname("\xff"), "nickname whitespace and invalid UTF-8");
  std::string name;
  for (int index = 0; 32 > index; ++index) {
    name.append(u8"\U0001f30a");
  }
  require(valid_nickname(name) && !valid_nickname(name + "a") && !valid_nickname(std::string(33, 'a')), "nickname scalar count");
}

}

int main() {
  ripple::test::check_message_text();
  return EXIT_SUCCESS;
}
