package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.modules.connection.Endpoint
import java.nio.ByteBuffer
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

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

  val namespace get() = binding.copyOf()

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
