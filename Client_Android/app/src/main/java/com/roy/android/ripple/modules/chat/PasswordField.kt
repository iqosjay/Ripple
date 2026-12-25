package com.roy.android.ripple.modules.chat

import android.content.Context
import android.text.InputType
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import androidx.annotation.StringRes
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout

internal class PasswordField(context: Context, @StringRes title: Int, next: Boolean) {
  val layout = TextInputLayout(context).apply {
    this.hint = context.getString(title)
    this.isSaveEnabled = false
    this.boxBackgroundMode = TextInputLayout.BOX_BACKGROUND_NONE
    this.endIconMode = TextInputLayout.END_ICON_PASSWORD_TOGGLE
  }
  val input = TextInputEditText(layout.context).apply {
    this.isSaveEnabled = false
    this.setSingleLine()
    this.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
    this.imeOptions = (if (next) { EditorInfo.IME_ACTION_NEXT } else { EditorInfo.IME_ACTION_DONE }) or EditorInfo.IME_FLAG_NO_EXTRACT_UI
  }

  init {
    layout.addView(input, MATCH_PARENT, WRAP_CONTENT)
  }
}
