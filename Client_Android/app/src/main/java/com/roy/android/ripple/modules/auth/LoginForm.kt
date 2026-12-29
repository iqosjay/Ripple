package com.roy.android.ripple.modules.auth

import android.content.Context
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.TextView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import java.nio.CharBuffer

// The form is scoped to a single virtual activity. Only a view-free draft crosses a configuration change.
internal class LoginForm(private val context: Context, private val presenter: LoginPresenter, purpose: PasswordPurpose? = null) {
  private val reset = PasswordPurpose.RESET == purpose
  val email = LoginField.email(context)
  val password = LoginField.password(context, if (reset) { R.string.password_reset_new } else { R.string.login_password }, next = null != purpose)
  val confirmation = purpose?.let {
    LoginField.password(context, if (reset) { R.string.password_reset_repeat } else { R.string.register_repeat }, next = false)
  }
  val code = LoginCodeInput(context)
  private val fields = listOfNotNull(email.input, password.input, confirmation?.input, code)
  private val errorColor = MaterialColors.getColor(email.layout, androidx.appcompat.R.attr.colorError)
  val codeError = message()
  val status = message()
  var onAddressEdited: (() -> Unit)? = null
  private var binding = false
  private var displayed = 0

  init {
    if (null != purpose) {
      password.layout.helperText = context.getString(R.string.register_rules)
    }
    email.input.doAfterTextChanged {
      if (!binding) {
        if (null == purpose) {
          bind { password.input.text?.clear() }
          onAddressEdited?.invoke()
        }
        presenter.editEmail(it.toString())
      }
    }
    password.input.doAfterTextChanged {
      if (!binding) {
        when (displayed) {
          R.string.register_rules      -> if (validPassword(it ?: "")) {
            presenter.dismissLoginError(displayed)
          } else {
            password.error(passwordError())
          }
          R.string.login_credentials,
          R.string.password_reset_done,
          R.string.register_mismatch   -> presenter.dismissLoginError(displayed)
        }
      }
    }
    confirmation?.input?.doAfterTextChanged {
      if (!binding && R.string.register_mismatch == displayed) {
        presenter.dismissLoginError(displayed)
      }
    }
    code.doAfterTextChanged {
      if (!binding && R.string.login_invalid_code == displayed && !it.isNullOrEmpty()) {
        presenter.dismissLoginError(displayed)
      }
    }
  }

  private fun message() = TextView(context).apply {
    this.setTextColor(errorColor)
    this.gravity = Gravity.CENTER
    this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    this.isVisible = false
  }

  private fun passwordError(): String {
    val value = password.input.text ?: ""
    val length = Character.codePointCount(value, 0, value.length)
    return if (length in passwordLength) {
      context.getString(R.string.login_password_characters)
    } else {
      context.getString(R.string.login_password_length, length)
    }
  }

  fun render(state: LoginState) {
    bind {
      email.input.let {
        if (it.text.toString() != state.email) {
          it.setText(state.email)
        }
      }
      email.layout.isEnabled = !state.busy
      password.layout.isEnabled = !state.busy
      confirmation?.layout?.isEnabled = !state.busy
      code.isEnabled = !state.busy
    }
    val issue = state.status
    val field = when (issue) {
      R.string.login_invalid_email, R.string.register_conflict -> email
      R.string.register_rules, R.string.login_credentials      -> password
      R.string.register_mismatch                               -> confirmation
      else                                                     -> null
    }
    email.error(if (field === email) { context.getString(issue) } else { null })
    password.error(when {
      R.string.register_rules == issue -> passwordError()
      field === password               -> context.getString(issue)
      else                             -> null
    })
    confirmation?.error(if (field === confirmation) { context.getString(issue) } else { null })
    code.invalid = R.string.login_invalid_code == issue && state.challenge
    codeError.isVisible = code.invalid
    if (code.invalid) {
      codeError.setText(issue)
    }
    status.isVisible = 0 != issue && null == field && !code.invalid
    if (status.isVisible) {
      status.setTextColor(if (state.completed) { context.palette().muted } else { errorColor })
      status.setText(issue)
    }
    displayed = issue
    val target = if (code.invalid) { code } else { field?.input }
    if (null != target && target.isShown && target.isEnabled && target.requestFocus()) {
      WindowCompat.getInsetsController(context.themeHost().window, target).show(WindowInsetsCompat.Type.ime())
    }
  }

  fun clear() = bind {
    displayed = 0
    code.text?.clear()
    password.input.text?.clear()
    confirmation?.input?.text?.clear()
  }

  fun capture(state: LoginState): LoginDraft {
    val focused = fields.indexOfFirst { it.isFocused }
    val field = fields.getOrNull(focused)
    return LoginDraft(state, password.input.text ?: "", confirmation?.input?.text, code.text ?: "", focused, field?.selectionStart ?: 0, field?.selectionEnd ?: 0)
  }

  fun restore(draft: LoginDraft, state: LoginState) = bind {
    draft.consume(state, null != confirmation) { secret, repeated, digits ->
      password.input.restore(secret)
      if (null != repeated) {
        confirmation?.input?.restore(repeated)
      }
      if (null != digits) {
        code.restore(digits)
      }
      if (R.string.register_rules == displayed) {
        password.error(passwordError())
      }
      val field = fields.getOrNull(draft.focused) ?: return@consume
      if (field === code && null == digits) {
        return@consume
      }
      if (field.isEnabled && field.requestFocus()) {
        field.setSelection(draft.start.coerceIn(0, field.length()), draft.end.coerceIn(0, field.length()))
      }
    }
  }

  // Rendering and restoring values must not dismiss an error or edit the account.
  private inline fun bind(block: () -> Unit) {
    binding = true
    try {
      block()
    } finally {
      binding = false
    }
  }

  private fun EditText.restore(value: CharArray) {
    // Editable copies the characters before the temporary buffer is erased.
    text.replace(0, length(), CharBuffer.wrap(value))
  }
}
