package com.roy.android.ripple.modules.chat

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import com.roy.android.ripple.modules.connection.Endpoint
import java.nio.ByteBuffer
import java.security.KeyStore
import java.security.MessageDigest
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal fun newOperationId(): ByteArray = UUID.randomUUID().let {
  ByteBuffer.allocate(16).putLong(it.mostSignificantBits).putLong(it.leastSignificantBits).array()
}

internal class Credentials(val access: ByteArray, val refresh: ByteArray, val operation: ByteArray)

internal class SessionVault(context: Context) {
  private companion object {
    const val KEY = "ripple.demo.session.v1"
    const val PROVIDER = "AndroidKeyStore"
    const val ACCOUNT = "account"
    const val ENVELOPE = "envelope"
    const val TOKEN_SIZE = 32
    const val IV_SIZE = 12
  }

  private val preferences = context.getSharedPreferences(KEY, Context.MODE_PRIVATE)

  // Only a public demo account number is needed to choose the first screen offline.
  val account: Int get() = preferences.getInt(ACCOUNT, 0)

  private fun key(create: Boolean): SecretKey {
    val store = KeyStore.getInstance(PROVIDER).apply { this.load(null) }
    val existing = store.getKey(KEY, null) as? SecretKey
    if (null != existing) {
      return existing
    }
    check(create)
    val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
      .setKeySize(256)
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).run {
      init(spec)
      generateKey()
    }
  }

  private fun binding(id: Int, endpoint: Endpoint): ByteArray = MessageDigest.getInstance("SHA-256").run {
    update("$KEY:$id:${endpoint.ip}:${endpoint.port}:".toByteArray())
    update(endpoint.device)
    digest(endpoint.ca)
  }

  fun seal(id: Int, endpoint: Endpoint, access: ByteArray, refresh: ByteArray): String {
    check(TOKEN_SIZE == access.size && TOKEN_SIZE == refresh.size)
    return Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.ENCRYPT_MODE, key(true))
      updateAAD(binding(id, endpoint))
      check(IV_SIZE == iv.size)
      // A lost refresh response must be recoverable with the same operation ID after restart.
      val encrypted = doFinal(access + refresh + newOperationId())
      Base64.encodeToString(iv + encrypted, Base64.NO_WRAP)
    }
  }

  fun load(id: Int, endpoint: Endpoint): Credentials {
    val encoded = checkNotNull(preferences.getString(ENVELOPE, null))
    val bytes = Base64.decode(encoded, Base64.NO_WRAP)
    val plain = Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes, 0, IV_SIZE))
      updateAAD(binding(id, endpoint))
      doFinal(bytes, IV_SIZE, bytes.size - IV_SIZE)
    }
    return ByteBuffer.wrap(plain).let { buffer ->
      check(2 * TOKEN_SIZE + 16 == buffer.remaining())
      Credentials(
        ByteArray(TOKEN_SIZE).also { buffer.get(it) },
        ByteArray(TOKEN_SIZE).also { buffer.get(it) },
        ByteArray(16).also { buffer.get(it) }
      )
    }
  }

  fun save(id: Int, sealed: String) {
    preferences.edit().putInt(ACCOUNT, id).putString(ENVELOPE, sealed).apply()
  }

  fun clear() {
    preferences.edit().clear().apply()
  }
}
