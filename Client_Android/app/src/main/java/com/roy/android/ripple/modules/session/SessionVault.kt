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
  val application: Context = context.applicationContext
  var syncDismissed: Boolean
    get() = preferences.getBoolean("syncDismissed", false)
    set(value) {
      preferences.edit().putBoolean("syncDismissed", value).apply()
    }
  var restoredHistory: Set<String>
    get() = preferences.getStringSet("restoredHistory", null).orEmpty().toSet()
    set(value) {
      preferences.edit().putStringSet("restoredHistory", value.toSet()).apply()
    }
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

  fun seal(id: Int, endpoint: Endpoint, access: ByteArray, refresh: ByteArray, deviceSecret: ByteArray, historyKey: SecretKey? = null): ByteArray {
    return SessionEnvelope(key(true), id, endpoint).seal(access, refresh, deviceSecret, historyKey)
  }

  fun load(id: Int, endpoint: Endpoint): Credentials {
    val encoded = checkNotNull(preferences.getString(ENVELOPE, null))
    return SessionEnvelope(key(false), id, endpoint).load(Base64.decode(encoded, Base64.NO_WRAP))
  }

  fun save(id: Int, sealed: ByteArray) {
    val encoded = Base64.encodeToString(sealed, Base64.NO_WRAP)
    preferences.edit().putInt(ACCOUNT, id).putString(ENVELOPE, encoded).apply()
  }

  // Retain only opaque event identifiers. Sign-out clears this namespace along with the credentials.
  fun seenNotices(): Set<String> = preferences.getStringSet("seenNotices", null).orEmpty().toSet()

  fun markNotices(ids: Set<String>) {
    preferences.edit().putStringSet("seenNotices", ids.toSet()).apply()
  }

  fun clear() {
    preferences.edit().clear().apply()
  }
}
