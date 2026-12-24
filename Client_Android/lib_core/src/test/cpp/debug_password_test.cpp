#include "debug_password_test.h"

#include <cstddef>
#include <cstdio>
#include <cstdlib>

#include <array>
#include <fstream>
#include <string_view>

#include <openssl/crypto.h>

#include "debug_password.h"

namespace ripple::test {
namespace {

static_assert(6 == kLengthDebugPassword);

struct fixture {
  std::array<char, kLengthDebugPassword + 3> bytes_{};  // Allow CRLF and one extra byte to detect overlong files.

  ~fixture() {
    OPENSSL_cleanse(bytes_.data(), bytes_.size());
  }
};

bool check_variants(char* bytes) noexcept {
  const std::string_view input(bytes, kLengthDebugPassword);
  for (const char digit : input) {
    if ('0' > digit || '9' < digit) {
      return false;
    }
  }
  if (!verify_debug_password(input) || verify_debug_password({}) || verify_debug_password(input.substr(1))) {
    return false;
  }

  // A trailing zero byte must be rejected even if HMAC key padding makes the derived value identical.
  const std::string_view extended(bytes, input.size() + 1);
  bytes[input.size()] = '\0';
  if (verify_debug_password(extended)) {
    return false;
  }
  bytes[input.size()] = '0';
  if (verify_debug_password(extended)) {
    return false;
  }

  // Change the same position each time so every candidate differs from the fixture by one byte.
  bytes[2] = '0' == bytes[2] ? '1' : '0';
  if (verify_debug_password(input)) {
    return false;
  }
  bytes[2] = 'x';
  if (verify_debug_password(input)) {
    return false;
  }
  bytes[2] = '\0';
  return !verify_debug_password(input);
}

}

bool check_debug_password(const char* path) {
  std::ifstream file;
  file.rdbuf()->pubsetbuf(nullptr, 0);
  file.open(path, std::ios::binary);
  fixture data;
  auto& bytes = data.bytes_;
  file.read(bytes.data(), static_cast<std::streamsize>(bytes.size()));
  if (!file.eof() || file.bad() || kLengthDebugPassword > file.gcount()) {
    return false;
  }
  const auto size = static_cast<std::size_t>(file.gcount());
  const std::string_view suffix(bytes.data() + kLengthDebugPassword, size - kLengthDebugPassword);
  return (suffix.empty() || "\n" == suffix || "\r\n" == suffix) && check_variants(bytes.data());
}

}

int main(int argc, char** argv) {
  if (2 != argc || !ripple::test::check_debug_password(argv[1])) {
    std::fputs("Debug password regression check failed.\n", stderr);
    return EXIT_FAILURE;
  }
  return EXIT_SUCCESS;
}
