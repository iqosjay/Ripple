package com.roy.android.ripple.modules.auth

import android.content.Context
import android.util.Base64
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.session.SessionEnvelope
import com.roy.android.ripple.modules.storage.StorageCipher
import java.nio.ByteBuffer
import java.nio.CharBuffer
import javax.crypto.SecretKey

internal class LoginPrefill(val address: String, val password: CharArray?) {
  fun clear() {
    password?.fill('\u0000')
  }
}

// The last successful login is independent of the session that logout revokes.
internal class LoginMemory(context: Context, private val key: (Boolean) -> SecretKey) {
  private companion object {
    const val ACCOUNT = "account"
    const val ADDRESS = "address"
    const val SECRET = "secret"
  }

  private val storage = context.getSharedPreferences("ripple.${SessionEnvelope.NAMESPACE}.login.prefill", Context.MODE_PRIVATE)

  fun forgetPassword() {
    storage.edit().remove(SECRET).apply()
  }

  fun save(endpoint: Endpoint, account: Int, address: String, password: CharArray?) {
    try {
      val cipher = LoginCipher(key(true), account, endpoint)
      val editor = storage.edit().clear().putInt(ACCOUNT, account)
      editor.putString(ADDRESS, Base64.encodeToString(cipher.address(address), Base64.NO_WRAP))
      if (null != password) {
        editor.putString(SECRET, Base64.encodeToString(cipher.password(address, password), Base64.NO_WRAP))
      }
      editor.apply()
    } catch (x: Throwable) {
      // An unavailable convenience store must not block a successful login or leave an old secret.
      storage.edit().clear().apply()
    }
  }

  fun read(endpoint: Endpoint): LoginPrefill? {
    val account = storage.getInt(ACCOUNT, 0)
    val address = storage.getString(ADDRESS, null) ?: return null
    val password = storage.getString(SECRET, null)
    return try {
      LoginCipher(key(false), account, endpoint).open(Base64.decode(address, Base64.NO_WRAP), password?.let { Base64.decode(it, Base64.NO_WRAP) })
    } catch (x: Throwable) {
      null
    }
  }
}

internal class LoginCipher(private val key: SecretKey, private val account: Int, private val endpoint: Endpoint) {
  private val mailbox = StorageCipher(key, "login.email.v1", account, endpoint)
  private fun credential(address: String) = StorageCipher(key, "login.password.v1:$address", account, endpoint)

  fun address(value: String) = mailbox.seal(value.toByteArray())

  fun password(address: String, value: CharArray): ByteArray {
    val buffer = Charsets.UTF_8.encode(CharBuffer.wrap(value))
    val bytes = ByteArray(buffer.remaining())
    try {
      buffer.get(bytes)
      return credential(address).seal(bytes)
    } finally {
      bytes.fill(0)
      if (buffer.hasArray()) {
        buffer.array().fill(0)
      }
    }
  }

  fun open(email: ByteArray, secret: ByteArray?): LoginPrefill {
    val address = mailbox.open(email).decodeToString()
    val password = secret?.let {
      val bytes = credential(address).open(it)
      try {
        val buffer = Charsets.UTF_8.decode(ByteBuffer.wrap(bytes))
        val value = CharArray(buffer.remaining())
        buffer.get(value)
        if (buffer.hasArray()) {
          buffer.array().fill('\u0000')
        }
        value
      } finally {
        bytes.fill(0)
      }
    }
    return LoginPrefill(address, password)
  }
}
