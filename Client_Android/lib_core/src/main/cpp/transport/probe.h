#pragma once

#include <cstdint>

#include <string_view>

#include "rpc_result.h"

namespace ripple {

rpc_result probe(std::string_view ip, std::uint16_t port, std::string_view pem_ca, std::string_view id_device);

}
