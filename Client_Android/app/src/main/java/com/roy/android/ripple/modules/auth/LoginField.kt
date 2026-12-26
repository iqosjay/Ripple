package com.roy.android.ripple.modules.auth

import android.content.Context
import android.text.InputType
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import androidx.annotation.StringRes
import androidx.appcompat.view.ContextThemeWrapper
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R

internal class LoginField private constructor(context: Context, @StringRes label: Int, password: Boolean, next: Boolean) {
  companion object {
    fun email(context: Context) = LoginField(context, R.string.login_email, password = false, next = true)

    fun password(context: Context, @StringRes label: Int, next: Boolean) = LoginField(context, label, password = true, next = next)
  }

  val layout = TextInputLayout(context).apply {
    this.isSaveEnabled = false
    this.hint = context.getString(label)
    this.boxBackgroundMode = TextInputLayout.BOX_BACKGROUND_OUTLINE
    if (password) {
      // Keep the visibility toggle available while the user corrects a password.
      this.errorIconDrawable = null
      this.endIconMode = TextInputLayout.END_ICON_PASSWORD_TOGGLE
    }
  }

  // RippleInput supplies the accent overlay. Restore MD2's matching editor padding and transparent background.
  private val editor = ContextThemeWrapper(layout.context, com.google.android.material.R.style.ThemeOverlay_MaterialComponents_TextInputEditText_OutlinedBox)
  val input = TextInputEditText(editor).apply {
    this.isSaveEnabled = false
    this.setSingleLine()
    this.inputType = InputType.TYPE_CLASS_TEXT or if (password) {
      InputType.TYPE_TEXT_VARIATION_PASSWORD
    } else {
      InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
    }
    this.imeOptions = (if (next) { EditorInfo.IME_ACTION_NEXT } else { EditorInfo.IME_ACTION_DONE }) or EditorInfo.IME_FLAG_NO_EXTRACT_UI
  }

  init {
    layout.addView(input, MATCH_PARENT, WRAP_CONTENT)
  }

  fun error(message: CharSequence?) {
    layout.let {
      if (it.error != message) {
        it.error = message
        if (null == message) {
          it.isErrorEnabled = false
        }
      }
    }
  }
}
