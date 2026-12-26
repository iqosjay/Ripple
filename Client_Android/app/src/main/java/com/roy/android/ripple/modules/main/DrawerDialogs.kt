package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.DialogInterface
import androidx.appcompat.app.AlertDialog
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.rippleDialog
import kotlinx.coroutines.CompletableDeferred

internal class DrawerDialogs(private val host: Context) {
  private var current: DialogInterface? = null

  fun dismiss() {
    current?.dismiss()
    current = null
  }

  suspend fun confirmLogout(): Int = rippleDialog(host)
    .setTitle(R.string.chat_logout)
    .setMessage(R.string.chat_logout_confirmation)
    .await()

  private suspend fun AlertDialog.Builder.await(): Int {
    dismiss()
    val result = CompletableDeferred<Int>()
    // Back, outside taps and a detached drawer must never authorize sign-out.
    val dialog = setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(R.string.chat_logout) { _, button -> result.complete(button) }
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .show()
    current = dialog
    try {
      return result.await()
    } finally {
      if (current === dialog) {
        current = null
      }
      dialog.dismiss()
    }
  }
}
