package com.roy.android.ripple.modules.session

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import com.roy.android.ripple.modules.auth.LoginMemory
import com.roy.android.ripple.modules.connection.Endpoint
import java.security.KeyStore
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

internal class SessionVault(context: Context) {
  private companion object {
    const val KEY = SessionEnvelope.ALIAS
    const val PROVIDER = "AndroidKeyStore"
    const val ACCOUNT = "account"
    const val ENVELOPE = "envelope"
  }

  private val preferences = context.getSharedPreferences(KEY, Context.MODE_PRIVATE)
  val login = LoginMemory(context, ::key)

  // The account marker alone can select the first screen but cannot unlock history.
  val account: Int get() = preferences.getInt(ACCOUNT, 0).takeIf { 10000 <= it } ?: 0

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

  fun draftWrappingKey(): SecretKey = key(false)

  fun seal(id: Int, endpoint: Endpoint, access: ByteArray, refresh: ByteArray, historyKey: SecretKey? = null): ByteArray {
    return SessionEnvelope(key(true), id, endpoint).seal(access, refresh, historyKey)
  }

  fun load(id: Int, endpoint: Endpoint): Credentials {
    val encoded = checkNotNull(preferences.getString(ENVELOPE, null))
    return SessionEnvelope(key(false), id, endpoint).load(Base64.decode(encoded, Base64.NO_WRAP))
  }

  fun save(id: Int, sealed: ByteArray) {
    val encoded = Base64.encodeToString(sealed, Base64.NO_WRAP)
    preferences.edit().putInt(ACCOUNT, id).putString(ENVELOPE, encoded).apply()
  }

  // Only pending application identifiers are retained. Sign-out clears the entire account namespace.
  fun seenRequests(): Set<Long> = preferences.getStringSet("seenRequests", null).orEmpty().mapNotNull { it.toLongOrNull() }.toSet()

  fun markRequests(ids: Set<Long>) {
    preferences.edit().putStringSet("seenRequests", ids.map { it.toString() }.toSet()).apply()
  }

  fun clear() {
    preferences.edit().clear().apply()
  }
}
