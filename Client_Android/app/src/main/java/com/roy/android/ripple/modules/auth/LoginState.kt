package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId

internal enum class PasswordPurpose {
  REGISTER, RESET
}

// A mailbox challenge can outlive the TLS connection. Keep only its opaque ID and operation ID in memory.
internal class LoginChallenge(val id: ByteArray, val operation: EmailOperation = EmailOperation())

internal class EmailOperation {
  private val id = newOperationId()

  fun run(reconnect: () -> Int, send: (ByteArray) -> Int): Int {
    val result = send(id)
    if (!transportFailure(result)) {
      return result
    }
    val opened = reconnect()
    return if (RippleClient.OK == opened) { send(id) } else { opened }
  }

  companion object {
    fun transportFailure(result: Int) = RippleClient.IO_ERROR == result || RippleClient.TIMEOUT == result || RippleClient.TLS_ERROR == result
  }
}

internal data class LoginState(
  val email: String = "",
  val server: String? = null,
  val purpose: PasswordPurpose? = null,
  val pending: LoginChallenge? = null,
  val resendAtMs: Long = 0L,
  val busy: Boolean = false,
  val status: Int = 0
) {
  // Check ASCII before case folding so Unicode lookalikes cannot turn into another mailbox.
  val address: String get() = email.trim().takeIf { it.all { c -> c in '!'..'~' } }?.lowercase().orEmpty()
  val challenge: Boolean get() = null != pending
  val completed: Boolean get() = R.string.registration_done == status || R.string.password_reset_done == status

  // Rotation retains the same form. Moving between forms only carries the address and a success notice.
  fun forScreen(next: PasswordPurpose?): LoginState {
    if (next == purpose) {
      return this
    }
    return LoginState(email, server, next, status = if (null == next && completed) { status } else { 0 })
  }

  fun bindServer(address: String?): LoginState {
    if (server == address) {
      return this
    }
    return LoginState(server = address, status = if (null == server) { status } else { 0 })
  }

  fun edit(value: String): LoginState {
    if (busy || email == value) {
      return this
    }
    val next = copy(email = value, status = 0)
    return if (address == next.address) { next } else { next.copy(pending = null, resendAtMs = 0L) }
  }

  fun remainingMs(now: Long): Long = (resendAtMs - now).coerceAtLeast(0L)
}

internal val passwordLength = 15..128

internal fun validPassword(value: CharSequence): Boolean {
  return Character.codePointCount(value, 0, value.length) in passwordLength && value.isNotBlank() && value.none { it.isISOControl() }
}

// A one-use handoff belongs to one address and endpoint. Never put it in a route, bundle or login state.
internal class RegistrationHandoff {
  private var address = ""
  private var endpoint: String? = null
  private var value: CharArray? = null

  fun set(state: LoginState, password: CharArray) {
    clear()
    address = state.address
    endpoint = state.server
    value = password.copyOf()
  }

  fun take(state: LoginState): CharArray? {
    if (address != state.address || endpoint != state.server) {
      clear()
      return null
    }
    val result = value
    value = null
    clear()
    return result
  }

  fun clear() {
    value?.fill('\u0000')
    value = null
    address = ""
    endpoint = null
  }
}
