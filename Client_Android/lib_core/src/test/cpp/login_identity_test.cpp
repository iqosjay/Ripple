#include "login_identity_test.h"

#include <cstdio>
#include <cstdlib>

#include <string>

#include "session/login_identity.h"

namespace ripple::test {
namespace {

void require(bool condition, const char* reason) {
  if (!condition) {
    std::fprintf(stderr, "Login identity check failed: %s\n", reason);
    std::exit(EXIT_FAILURE);
  }
}

}

void check_login_identity() {
  using namespace login_identity;
  constexpr auto kAddress = "a.b+_%1@sub-1.example.test";
  require(valid_recipient(kAddress), "lowercase canonical address");
  for (const auto address : {"", "@a.b", "a", "a@@b.c", ".a@b.c", "a.@b.c", "a..b@c.d", "a b@c.d", "a@b", "a@.b", "a@b.", "a@b..c", "a@-b.c",
                             "a@b.c-", "a@b_.c", "a@b.c\n", "A@b.c", u8"\u6d9f@b.c"}) {
    require(!valid_recipient(address), "invalid mailbox");
  }
  const std::string label(63, 'd');
  const auto address = std::string(64, 'a') + "@" + label + "." + label + "." + std::string(61, 'x');
  require(254 == address.size() && valid_recipient(address) && !valid_recipient(address + "x"), "mailbox length");
  require(!valid_recipient(std::string(65, 'a') + "@b.c") && !valid_recipient("a@" + label + "b.c"), "component length");
  require(valid_account(10000, kAddress, kAddress) && valid_account(10001, kAddress, {}), "login and restore");
  require(!valid_account(10000, kAddress, "other@example.test") && !valid_account(0, kAddress, {}), "unexpected account");
  for (const auto id : {kIdAlice, kIdBob}) {
    const auto fixture = demo_email(id);
    require(valid_account(id, fixture, fixture) && !valid_recipient(fixture), "demo sign-in");
    require(!valid_account(id, kAddress, kAddress) && !valid_account(10000, fixture, fixture), "demo separation");
  }
}

}

int main() {
  ripple::test::check_login_identity();
  return EXIT_SUCCESS;
}
