package com.roy.android.ripple.modules.chat

import android.app.AlertDialog
import android.content.Context
import android.text.InputType
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.appcompat.widget.AppCompatEditText
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.profile.validNickname
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.CompletableDeferred

internal fun validGroupName(value: String) = validNickname(value.trim())

// Both prompts belong to the visible activity. Cancelling its scope also dismisses the IME.
internal class GroupEntry(private val context: Context) {
  companion object {
    const val OK = 1
    private const val CANCEL = 0
    private const val CREATE = 2
    private const val JOIN = 3
  }

  var id = 0
    private set
  var name = ""
    private set

  suspend fun await(): Int {
    val choice = CompletableDeferred<Int>()
    val options = arrayOf(context.getString(R.string.group_create), context.getString(R.string.group_join))
    val dialog = AlertDialog.Builder(context)
      .setTitle(R.string.menu_group_chat)
      .setItems(options) { _, which -> choice.complete(if (0 == which) { CREATE } else { JOIN }) }
      .setNegativeButton(android.R.string.cancel, null)
      .setOnDismissListener { choice.complete(CANCEL) }
      .show()
    val mode = try {
      choice.await()
    } finally {
      dialog.dismiss()
    }
    if (CANCEL == mode) {
      return CANCEL
    }
    val create = CREATE == mode
    val action = if (create) { R.string.group_create } else { R.string.group_join }
    val input = AppCompatEditText(context).apply {
      this.setSingleLine()
      this.setHint(if (create) { R.string.group_name_hint } else { R.string.group_number_hint })
      this.inputType = if (create) { InputType.TYPE_CLASS_TEXT } else { InputType.TYPE_CLASS_NUMBER }
    }
    val body = FrameLayout(context).apply {
      this.setPadding(20.dpi, 8.dpi, 20.dpi, 0)
      this.addView(input, FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT)
    }
    val result = CompletableDeferred<Int>()
    val prompt = AlertDialog.Builder(context)
      .setTitle(action)
      .setMessage(if (create) { R.string.group_create_hint } else { R.string.group_join_hint })
      .setView(body)
      .setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(action, null)
      .setOnDismissListener { result.complete(CANCEL) }
      .create()
    try {
      input.requestFocus()
      prompt.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
      prompt.show()
      prompt.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
        val value = input.text.toString().trim()
        if (create) {
          if (!validGroupName(value)) {
            input.error = context.getString(R.string.group_name_hint)
            return@setOnClickListener
          }
          name = value
        } else {
          id = value.toIntOrNull() ?: 0
          if (0 >= id) {
            input.error = context.getString(R.string.group_number_hint)
            return@setOnClickListener
          }
        }
        result.complete(OK)
      }
      return result.await()
    } finally {
      prompt.dismiss()
    }
  }
}
