package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.connection.HostedServer

internal enum class DemoAccount(val id: Int, val label: Int) {
  ALICE(1001, R.string.demo_alice),
  BOB(1002, R.string.demo_bob);

  companion object {
    fun forId(id: Int) = entries.firstOrNull { it.id == id }
  }
}

internal fun demoPeer(userId: Int): Int? = when (DemoAccount.forId(userId)) {
  DemoAccount.ALICE -> DemoAccount.BOB.id
  DemoAccount.BOB   -> DemoAccount.ALICE.id
  null              -> null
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
    return if (DemoClient.OK == opened) { send(id) } else { opened }
  }

  companion object {
    fun transportFailure(result: Int) = DemoClient.IO_ERROR == result || DemoClient.TIMEOUT == result || DemoClient.TLS_ERROR == result
  }
}

internal data class LoginState(
  val selected: DemoAccount? = null,
  val email: String = "",
  val server: String? = null,
  val pending: LoginChallenge? = null,
  val resendAtMs: Long = 0L,
  val busy: Boolean = false,
  val status: Int = 0
) {
  // Check ASCII before case folding so Unicode lookalikes cannot turn into another mailbox.
  val address: String get() = email.trim().takeIf { it.all { c -> c in '!'..'~' } }?.lowercase().orEmpty()
  val challenge: Boolean get() = null != pending
  val hostedDemo: Boolean get() = HostedServer.DEMO_ADDRESS == server

  fun bindServer(address: String?): LoginState {
    if (server == address) {
      return this
    }
    val account = when {
      HostedServer.DEMO_ADDRESS == address  -> selected ?: DemoAccount.ALICE
      HostedServer.EMAIL_ADDRESS == address -> null
      null == server                        -> selected
      else                                  -> null
    }
    return LoginState(selected = account, server = address, status = if (null == server) { status } else { 0 })
  }

  fun edit(value: String): LoginState {
    if (busy || null != selected || email == value) {
      return this
    }
    val next = copy(email = value, status = 0)
    return if (address == next.address) { next } else { next.copy(pending = null, resendAtMs = 0L) }
  }

  fun select(account: DemoAccount?): LoginState {
    if (busy || selected == account) {
      return this
    }
    return LoginState(selected = account, server = server)
  }

  // Back abandons the challenge without letting the same account skip its resend cooldown.
  fun cancelEntry(): LoginState {
    if (busy || !challenge) {
      return this
    }
    return copy(pending = null, status = 0)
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
    if (address != state.address || endpoint != state.server || null != state.selected) {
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
