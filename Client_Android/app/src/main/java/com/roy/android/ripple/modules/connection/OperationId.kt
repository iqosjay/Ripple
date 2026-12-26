package com.roy.android.ripple.modules.connection

import java.nio.ByteBuffer
import java.util.UUID

internal fun newOperationId(): ByteArray = UUID.randomUUID().let {
  ByteBuffer.allocate(16).putLong(it.mostSignificantBits).putLong(it.leastSignificantBits).array()
}
