package com.roy.android.ripple.modules.connection

import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient

internal fun rpcError(code: Int): Int = when (code) {
  RippleClient.INVALID_CODE   -> R.string.login_invalid_code
  RippleClient.RATE_LIMITED   -> R.string.login_throttled
  RippleClient.TIMEOUT        -> R.string.server_timeout
  RippleClient.TLS_ERROR      -> R.string.server_tls_error
  RippleClient.PROTOCOL_ERROR -> R.string.server_protocol_error
  RippleClient.UNSUPPORTED    -> R.string.login_unsupported
  RippleClient.UNAVAILABLE    -> R.string.service_unavailable
  RippleClient.INVALID        -> R.string.message_invalid
  else                        -> R.string.server_network_error
}

internal fun RippleClient.connect(endpoint: Endpoint): Int = open(endpoint.ip, endpoint.port, endpoint.ca, endpoint.device)
