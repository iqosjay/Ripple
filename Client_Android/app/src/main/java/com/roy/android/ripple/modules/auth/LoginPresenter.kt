package com.roy.android.ripple.modules.auth

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.connect
import com.roy.android.ripple.modules.connection.rpcError
import java.nio.CharBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext

internal class LoginPresenter(private val currentEndpoint: () -> Endpoint?, private val session: Session, private val memory: LoginMemory? = null) {
  interface View {
    fun render(state: LoginState)
  }

  // The session owner must wait for a pending login before closing the native client.
  interface Session {
    val signedIn: Boolean
    fun launchLogin(action: suspend (RippleClient) -> Unit)
    suspend fun onSignedIn(link: RippleClient, endpoint: Endpoint)
  }

  private val handoff = RegistrationHandoff()
  private var view: View? = null
  var state = LoginState()
    private set

  fun reset(expired: Boolean = false) {
    handoff.clear()
    state = LoginState(status = if (expired) { R.string.login_expired } else { 0 })
  }

  fun attach(view: View, purpose: PasswordPurpose? = null) {
    this.view = view
    val server = currentEndpoint()?.let { "${it.ip}:${it.port}" }
    updateLogin(state.bindServer(server).forScreen(purpose))
  }

  fun resumeSignIn(): CharArray? {
    if (!state.busy) {
      val completed = R.string.registration_done == state.status
      if (state.challenge || 0L != state.resendAtMs || completed) {
        updateLogin(state.copy(pending = null, resendAtMs = 0L, status = 0))
      }
    }
    return handoff.take(state)
  }

  fun detach(view: View) {
    if (this.view === view) {
      this.view = null
    }
  }

  private fun updateLogin(next: LoginState) {
    state = next
    view?.render(next)
  }

  fun editEmail(value: String) {
    val next = state.edit(value)
    if (next.challenge != state.challenge || next.resendAtMs != state.resendAtMs || next.status != state.status) {
      updateLogin(next)
    } else {
      state = next
    }
  }

  fun dismissLoginError(status: Int) {
    if (!state.busy && 0 != status && status == state.status) {
      updateLogin(state.copy(status = 0))
    }
  }

  fun resetChallenge() {
    if (!state.busy) {
      updateLogin(state.copy(pending = null, resendAtMs = 0L, status = 0))
    }
  }

  fun requestCode() {
    if (session.signedIn || state.busy || null == state.purpose || state.completed || 0L < state.remainingMs(SystemClock.elapsedRealtime())) {
      return
    }
    if (!RippleClient.validEmail(state.address)) {
      return updateLogin(state.copy(status = R.string.login_invalid_email))
    }
    authenticate(null)
  }

  fun forgetPassword() {
    memory?.forgetPassword()
  }

  suspend fun prefill(accept: (LoginPrefill) -> Boolean) {
    val before = state
    val endpoint = currentEndpoint() ?: return
    if (before.busy || before.completed || null != before.purpose || session.signedIn || null == memory) {
      return
    }
    var saved: LoginPrefill? = null
    try {
      withContext(Dispatchers.IO) { saved = memory.read(endpoint) }
      val value = saved ?: return
      if (state !== before || (before.email.isNotEmpty() && before.address != value.address)) {
        return
      }
      if (accept(value)) {
        updateLogin(before.copy(email = value.address))
      }
    } finally {
      saved?.clear()
    }
  }

  fun signIn(password: CharSequence, remember: Boolean = false) {
    if (session.signedIn || state.busy || null != state.purpose) {
      return
    }
    if (!RippleClient.validEmail(state.address)) {
      return updateLogin(state.copy(status = R.string.login_invalid_email))
    }
    if (!validPassword(password)) {
      return updateLogin(state.copy(status = R.string.register_rules))
    }
    authenticate(null, CharArray(password.length) { password[it] }, remember)
  }

  fun setPassword(code: String, password: CharSequence, confirmation: CharSequence) {
    if (session.signedIn || state.busy || null == state.purpose || state.completed) {
      return
    }
    val error = when {
      !state.challenge || 6 != code.length || code.any { it !in '0'..'9' } -> R.string.login_invalid_code
      !validPassword(password)                                             -> R.string.register_rules
      !password.contentEquals(confirmation)                                -> R.string.register_mismatch
      else                                                                 -> 0
    }
    if (0 != error) {
      return updateLogin(state.copy(status = error))
    }
    authenticate(code, CharArray(password.length) { password[it] })
  }

  private fun RippleClient.authenticate(endpoint: Endpoint, attempt: LoginState, code: String?, password: CharArray?): Int {
    if (null != password) {
      val buffer = Charsets.UTF_8.encode(CharBuffer.wrap(password))
      val bytes = ByteArray(buffer.remaining())
      try {
        buffer.get(bytes)
        if (null == code) {
          val opened = connect(endpoint)
          return if (RippleClient.OK == opened) { passwordLogin(attempt.address, bytes) } else { opened }
        }
        val challenge = checkNotNull(attempt.pending)
        return challenge.operation.run({ connect(endpoint) }) { op ->
          when (checkNotNull(attempt.purpose)) {
            PasswordPurpose.REGISTER -> register(attempt.address, code, challenge.id, op, bytes)
            PasswordPurpose.RESET    -> resetPassword(attempt.address, code, challenge.id, op, bytes)
          }
        }
      } finally {
        bytes.fill(0)
        if (buffer.hasArray()) {
          buffer.array().fill(0)
        }
      }
    }
    if (!attempt.challenge) {
      val opened = connect(endpoint)
      if (RippleClient.OK != opened) {
        return opened
      }
    }
    return EmailOperation().run({ connect(endpoint) }) { op ->
      when (checkNotNull(attempt.purpose)) {
        PasswordPurpose.REGISTER -> requestCode(attempt.address, op)
        PasswordPurpose.RESET    -> requestResetCode(attempt.address, op)
      }
    }
  }

  private fun authenticate(code: String?, password: CharArray? = null, remember: Boolean = false) {
    if (session.signedIn || state.busy) {
      password?.fill('\u0000')
      return
    }
    val endpoint = currentEndpoint()
    if (null == endpoint) {
      password?.fill('\u0000')
      return updateLogin(state.copy(status = R.string.login_setup))
    }
    val attempt = state
    val requesting = null == code && null == password
    updateLogin(state.copy(busy = true, status = 0))
    session.launchLogin { link ->
      try {
        val result = withContext(Dispatchers.IO) { link.authenticate(endpoint, attempt, code, password) }
        val resendAt = if (requesting) { SystemClock.elapsedRealtime() + link.resendAfterMs } else { attempt.resendAtMs }
        if (RippleClient.OK != result) {
          val interrupted = EmailOperation.transportFailure(result)
          val challenge = when {
            RippleClient.INVALID_CODE == result                -> attempt.pending?.let { LoginChallenge(it.id) }
            RippleClient.RATE_LIMITED == result || interrupted -> attempt.pending
            else                                               -> null
          }
          val registering = null != code && PasswordPurpose.REGISTER == attempt.purpose
          val status = when {
            RippleClient.REJECTED == result && null == attempt.purpose -> R.string.login_credentials
            RippleClient.INVALID == result && registering              -> R.string.register_conflict
            RippleClient.INVALID != result                             -> rpcError(result)
            null != code                                               -> R.string.login_invalid_code
            else                                                       -> R.string.login_unsupported
          }
          updateLogin(attempt.copy(pending = challenge, resendAtMs = resendAt, status = status))
        } else if (requesting) {
          updateLogin(attempt.copy(pending = LoginChallenge(link.challengeId), resendAtMs = resendAt, status = 0))
        } else if (PasswordPurpose.RESET == attempt.purpose) {
          // Reset never creates a session or transfers a password to the sign-in form.
          handoff.clear()
          forgetPassword()
          updateLogin(attempt.copy(pending = null, resendAtMs = 0L, status = R.string.password_reset_done))
        } else if (PasswordPurpose.REGISTER == attempt.purpose) {
          handoff.set(attempt, checkNotNull(password))
          updateLogin(attempt.copy(pending = null, resendAtMs = 0L, status = R.string.registration_done))
        } else {
          withContext(Dispatchers.IO) {
            memory?.save(endpoint, link.userId, attempt.address, password?.takeIf { remember })
          }
          session.onSignedIn(link, endpoint)
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        updateLogin(state.copy(busy = false, pending = null, status = R.string.account_storage))
      } finally {
        password?.fill('\u0000')
      }
    }
  }
}
