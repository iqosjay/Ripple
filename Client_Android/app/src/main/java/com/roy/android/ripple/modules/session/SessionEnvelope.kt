package com.roy.android.ripple.modules.session

import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.storage.StorageCipher
import java.nio.ByteBuffer
import java.security.SecureRandom
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

internal class Credentials(
  val access: ByteArray,
  val refresh: ByteArray,
  val operation: ByteArray,
  val historyKey: SecretKey
)

internal class SessionEnvelope(key: SecretKey, account: Int, endpoint: Endpoint) {
  companion object {
    // This identifies the new service generation, independent of future negotiated layers.
    const val NAMESPACE = "rl1"
    const val ALIAS = "ripple.$NAMESPACE.session"
    private const val TOKEN_SIZE = 32
    private const val SESSION_SIZE = 2 * TOKEN_SIZE + 16
    private const val KEY_SIZE = 32
  }

  private val cipher = StorageCipher(key, ALIAS, account, endpoint)

  // Only a new login rotates the data key. Token rotation must leave committed history readable.
  fun seal(access: ByteArray, refresh: ByteArray, historyKey: SecretKey? = null): ByteArray {
    require(TOKEN_SIZE == access.size && TOKEN_SIZE == refresh.size)
    val key = historyKey?.encoded ?: ByteArray(KEY_SIZE).also { SecureRandom().nextBytes(it) }
    require(KEY_SIZE == key.size)
    val plain = ByteBuffer.allocate(SESSION_SIZE + KEY_SIZE).put(access).put(refresh).put(newOperationId()).put(key).array()
    try {
      return cipher.seal(plain)
    } finally {
      key.fill(0)
      plain.fill(0)
    }
  }

  fun load(bytes: ByteArray): Credentials {
    val plain = cipher.open(bytes)
    val key = ByteArray(KEY_SIZE)
    try {
      require(SESSION_SIZE + KEY_SIZE == plain.size)
      val buffer = ByteBuffer.wrap(plain)
      val access = ByteArray(TOKEN_SIZE).also { buffer.get(it) }
      val refresh = ByteArray(TOKEN_SIZE).also { buffer.get(it) }
      val operation = ByteArray(16).also { buffer.get(it) }
      buffer.get(key)
      return Credentials(access, refresh, operation, SecretKeySpec(key, "AES"))
    } finally {
      plain.fill(0)
      key.fill(0)
    }
  }
}
