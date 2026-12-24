#include "debug_password.h"

#include <array>

#include <openssl/crypto.h>
#include <openssl/evp.h>

#include "debug_password_data.h"

namespace ripple {

bool verify_debug_password(std::string_view input) noexcept {
  using debug_password_data::kDigest;
  using debug_password_data::kIterations;
  using debug_password_data::kSalt;
  static_assert(16 == kSalt.size() && 32 == kDigest.size() && 600000 <= kIterations);
  // Enforce the PIN format before HMAC key padding can hide trailing zero bytes.
  if (kLengthDebugPassword != input.size()) {
    return false;
  }
  for (const char digit : input) {
    if ('0' > digit || '9' < digit) {
      return false;
    }
  }

  std::array<unsigned char, kDigest.size()> derived{};
  const int result = PKCS5_PBKDF2_HMAC(
    input.data(),
    static_cast<int>(input.size()),
    kSalt.data(),
    static_cast<int>(kSalt.size()),
    kIterations,
    EVP_sha256(),
    static_cast<int>(derived.size()),
    derived.data()
  );
  const bool verified = 1 == result && 0 == CRYPTO_memcmp(derived.data(), kDigest.data(), derived.size());
  OPENSSL_cleanse(derived.data(), derived.size());
  return verified;
}

}
