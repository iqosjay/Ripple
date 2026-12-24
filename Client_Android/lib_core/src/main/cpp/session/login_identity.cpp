#include "login_identity.h"

namespace ripple::login_identity {

// Keep the public fixture addresses outside the ordinary registration path.
std::string_view demo_email(int id_user) {
  switch (id_user) {
    case kIdAlice:
      return "alice@example.test";
    case kIdBob:
      return "bob@example.test";
    default:
      return {};
  }
}

bool valid_recipient(std::string_view address) {
  constexpr std::string_view kLocal = "abcdefghijklmnopqrstuvwxyz0123456789._%+-";
  constexpr std::string_view kLabel = "abcdefghijklmnopqrstuvwxyz0123456789-";
  if (kLimitEmailBytes < address.size() || demo_email(kIdAlice) == address || demo_email(kIdBob) == address) {
    return false;
  }
  const auto at = address.find('@');
  if (0 == at || 64 < at) {
    return false;
  }
  const auto local = address.substr(0, at);
  auto domain = address.substr(at + 1);
  if ('.' == local.front() || '.' == local.back() || std::string_view::npos != local.find("..") || std::string_view::npos != local.find_first_not_of(kLocal) ||
      std::string_view::npos == domain.find('.')) {
    return false;
  }
  for (;;) {
    const auto dot = domain.find('.');
    const auto label = domain.substr(0, dot);
    if (label.empty() || 63 < label.size() || '-' == label.front() || '-' == label.back() || std::string_view::npos != label.find_first_not_of(kLabel)) {
      return false;
    }
    if (std::string_view::npos == dot) {
      return true;
    }
    domain.remove_prefix(dot + 1);
  }
}

bool valid_account(int id_user, std::string_view address, std::string_view expected) {
  if (!expected.empty() && address != expected) {
    return false;
  }
  const auto fixture = demo_email(id_user);
  return fixture.empty() ? 10000 <= id_user && valid_recipient(address) : fixture == address;
}

}
