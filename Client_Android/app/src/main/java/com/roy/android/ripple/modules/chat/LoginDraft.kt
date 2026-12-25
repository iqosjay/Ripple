package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.R

// Never serialize credentials into saved instance state, routes or persistent storage.
internal class LoginDraft(
  private val source: LoginState,
  password: CharSequence,
  confirmation: CharSequence?,
  code: CharSequence,
  val focused: Int,
  val start: Int,
  val end: Int
) {
  private val secret = password.copyChars()
  private val repeated = confirmation?.copyChars()
  private val digits = if (source.challenge) { code.copyChars() } else { null }
  private var consumed = false

  private fun CharSequence.copyChars() = CharArray(length) { get(it) }

  fun consume(target: LoginState, registering: Boolean, restore: (CharArray, CharArray?, CharArray?) -> Unit) {
    try {
      if (consumed || registering != (null != repeated) || R.string.registration_done == target.status ||
        source.server != target.server || source.selected != target.selected || source.email != target.email) {
        return
      }
      // A resend or rejected code can replace the challenge while the host is being recreated.
      restore(secret, repeated, if (source.pending === target.pending) { digits } else { null })
    } finally {
      clear()
    }
  }

  fun clear() {
    consumed = true
    secret.fill('\u0000')
    repeated?.fill('\u0000')
    digits?.fill('\u0000')
  }
}
