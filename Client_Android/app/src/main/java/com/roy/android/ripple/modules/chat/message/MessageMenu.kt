package com.roy.android.ripple.modules.chat.message

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.DialogInterface
import android.view.View
import android.widget.FrameLayout
import androidx.appcompat.widget.PopupMenu
import com.google.android.material.checkbox.MaterialCheckBox
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.CompletableDeferred

internal class MessageMenu(private val context: Context) {
  companion object {
    const val CANCEL = 0
    const val DELETE = 1
    const val FOR_EVERYONE = 2
    private const val COPY = 3
  }

  suspend fun choose(anchor: View, row: ChatMessage, mine: Boolean, peer: String, deleteOnly: Boolean): Int {
    val host = context.themeHost()
    if (!anchor.isShown || host.isFinishing || host.isDestroyed) {
      return CANCEL
    }
    if (!deleteOnly && DELETE != options(anchor, row)) {
      return CANCEL
    }
    if (host.isFinishing || host.isDestroyed) {
      return CANCEL
    }
    return confirmDelete(mine, peer)
  }

  private suspend fun options(anchor: View, row: ChatMessage): Int {
    val options = PopupMenu(context, anchor)
    if (row.text.isNotEmpty()) {
      options.menu.add(0, COPY, 0, android.R.string.copy)
    }
    options.menu.add(0, DELETE, 1, R.string.chat_delete)
    val result = options.await()
    if (COPY == result) {
      val clipboard = context.getSystemService(ClipboardManager::class.java)
      clipboard?.setPrimaryClip(ClipData.newPlainText(null, row.text))
    }
    return result
  }

  private suspend fun confirmDelete(mine: Boolean, peer: String): Int {
    val dialog = rippleDialog(context)
      .setTitle(R.string.chat_delete_title)
      .setMessage(R.string.chat_delete_confirmation)
    val both = if (mine) {
      MaterialCheckBox(dialog.context).apply {
        this.text = context.getString(R.string.chat_delete_both, peer)
        this.setPaddingRelative(8.dpi, 0, 0, 0)
      }.also { box ->
        val margin = 20.dpi
        dialog.setView(FrameLayout(dialog.context).apply {
          this.setPaddingRelative(margin, 0, margin, 0)
          this.addView(box)
        })
      }
    } else {
      null
    }
    if (DialogInterface.BUTTON_POSITIVE != dialog.await()) {
      return CANCEL
    }
    return if (both?.isChecked ?: false) { FOR_EVERYONE } else { DELETE }
  }

  private suspend fun PopupMenu.await(): Int {
    val result = CompletableDeferred<Int>()
    setOnMenuItemClickListener { result.complete(it.itemId) }
    setOnDismissListener { result.complete(CANCEL) }
    show()
    try {
      return result.await()
    } finally {
      dismiss()
    }
  }

  private suspend fun MaterialAlertDialogBuilder.await(): Int {
    val result = CompletableDeferred<Int>()
    val dialog = setPositiveButton(R.string.chat_delete) { _, button -> result.complete(button) }
      .setNegativeButton(android.R.string.cancel, null)
      .setOnDismissListener { result.complete(CANCEL) }
      .show()
    try {
      return result.await()
    } finally {
      dialog.dismiss()
    }
  }
}
