#include "probe.h"

#include "rpc_session.h"

namespace ripple {

rpc_result probe(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device) {
  rpc_session session;
  const auto result = session.open(ip, port, pem_ca, id_device);
  // Preserve the original six-result probe API even if Hello returns a business error.
  return rpc_result::kProtocol < result ? rpc_result::kProtocol : result;
}

}
