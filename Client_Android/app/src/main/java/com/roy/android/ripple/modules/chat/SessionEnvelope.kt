package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.modules.connection.Endpoint
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

internal fun newOperationId(): ByteArray = UUID.randomUUID().let {
  ByteBuffer.allocate(16).putLong(it.mostSignificantBits).putLong(it.leastSignificantBits).array()
}

internal class StorageCipher(private val key: SecretKey, purpose: String, account: Int, endpoint: Endpoint) {
  private companion object {
    const val IV_SIZE = 12
    const val TAG_SIZE = 16
  }

  // Keep the original session binding byte-for-byte compatible with pre-cache installations.
  private val binding = MessageDigest.getInstance("SHA-256").run {
    require(0 < account && 16 == endpoint.device.size)
    update("$purpose:$account:${endpoint.ip}:${endpoint.port}:".toByteArray())
    update(endpoint.device)
    digest(endpoint.ca)
  }

  private fun aad(row: Long?) = if (null == row) {
    binding
  } else {
    ByteBuffer.allocate(binding.size + Long.SIZE_BYTES).put(binding).putLong(row).array()
  }

  fun seal(plain: ByteArray, row: Long? = null): ByteArray = Cipher.getInstance("AES/GCM/NoPadding").run {
    init(Cipher.ENCRYPT_MODE, key)
    check(IV_SIZE == iv.size)
    updateAAD(aad(row))
    iv + doFinal(plain)
  }

  fun open(bytes: ByteArray, row: Long? = null): ByteArray = Cipher.getInstance("AES/GCM/NoPadding").run {
    require(IV_SIZE + TAG_SIZE <= bytes.size)
    init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_SIZE * 8, bytes, 0, IV_SIZE))
    updateAAD(aad(row))
    doFinal(bytes, IV_SIZE, bytes.size - IV_SIZE)
  }
}

internal class Credentials(
  val access: ByteArray,
  val refresh: ByteArray,
  val operation: ByteArray,
  val historyKey: SecretKey,
  val upgrade: ByteArray?
)

internal class SessionEnvelope(key: SecretKey, account: Int, endpoint: Endpoint) {
  companion object {
    // Existing email sessions use this exact Keystore alias and authenticated binding.
    const val ALIAS = "ripple.demo.session.v1"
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
      require(SESSION_SIZE == plain.size || SESSION_SIZE + KEY_SIZE == plain.size)
      val buffer = ByteBuffer.wrap(plain)
      val access = ByteArray(TOKEN_SIZE).also { buffer.get(it) }
      val refresh = ByteArray(TOKEN_SIZE).also { buffer.get(it) }
      val operation = ByteArray(16).also { buffer.get(it) }
      val upgrade = if (buffer.hasRemaining()) {
        buffer.get(key)
        null
      } else {
        // A refresh may already have reached the server. Preserve its operation ID during migration.
        SecureRandom().nextBytes(key)
        val updated = plain + key
        try {
          cipher.seal(updated)
        } finally {
          updated.fill(0)
        }
      }
      return Credentials(access, refresh, operation, SecretKeySpec(key, "AES"), upgrade)
    } finally {
      plain.fill(0)
      key.fill(0)
    }
  }
}
