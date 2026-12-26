package com.roy.android.ripple.modules.connection

internal fun fixtureEndpoint(
  ip: String = "127.0.0.1",
  port: Int = 7443,
  ca: ByteArray = byteArrayOf(1, 2, 3),
  device: ByteArray = ByteArray(16)
) = Endpoint(ip, port, ca, device)
