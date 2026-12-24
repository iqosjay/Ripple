package com.roy.android.ripple.modules.main

import android.app.AlertDialog
import android.content.Context
import android.content.DialogInterface
import android.content.Intent
import android.net.Uri
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.method.LinkMovementMethod
import android.text.style.ClickableSpan
import android.view.View
import android.widget.ScrollView
import android.widget.TextView
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.base.openExternal
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.theme.palette
import kotlinx.coroutines.CompletableDeferred

internal class DrawerDialogs(private val host: Context) {
  private var current: DialogInterface? = null

  fun dismiss() {
    current?.dismiss()
    current = null
  }

  private fun display(builder: MaterialAlertDialogBuilder) {
    dismiss()
    current = builder.show().apply {
      this.setOnDismissListener {
        if (current === it) {
          current = null
        }
      }
    }
  }

  fun about() {
    val links = SpannableStringBuilder()
    fun link(label: String, action: () -> Unit) {
      links.run {
        val start = length
        append(label)
        setSpan(object : ClickableSpan() {
          override fun onClick(widget: View) = action()
        }, start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
      }
    }
    val email = host.getString(R.string.drawer_email)
    link(email) { host.openExternal(Intent(Intent.ACTION_SENDTO, Uri.fromParts("mailto", email, null))) }
    links.append("\n\n")
    val repositoryURL = host.getString(R.string.drawer_repository_url)
    link(repositoryURL) { host.openURL(repositoryURL) }

    val text = TextView(host).apply {
      this.textSize = 16f
      this.setLinkTextColor(host.palette().actionText)
      this.text = links
      this.movementMethod = LinkMovementMethod.getInstance()
      this.setPadding(host.drawerDp(24), host.drawerDp(16), host.drawerDp(24), host.drawerDp(16))
    }
    val version = host.packageManager.getPackageInfo(host.packageName, 0).versionName.orEmpty()
    display(MaterialAlertDialogBuilder(host, R.style.DrawerDialog).apply {
      this.setTitle(host.getString(R.string.drawer_version, host.getString(R.string.app_name), version))
      this.setView(ScrollView(host).apply { this.addView(text) })
      this.setPositiveButton(android.R.string.ok, null)
    })
  }

  suspend fun confirmLogout(): Int = AlertDialog.Builder(host)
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
