package com.roy.android.ripple.base

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.themeHost

internal fun Context.openURL(url: String) {
  val request = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
    this.addCategory(Intent.CATEGORY_BROWSABLE)
    this.selector = Intent(Intent.ACTION_VIEW, Uri.parse("https:")).addCategory(Intent.CATEGORY_BROWSABLE)
  }
  openExternal(request)
}

internal fun Context.openExternal(request: Intent) {
  try {
    themeHost().startActivity(request)
  } catch (x: Throwable) {
    if (x !is ActivityNotFoundException && x !is SecurityException) {
      throw x
    }
    Toast.makeText(this, R.string.drawer_no_handler, Toast.LENGTH_LONG).show()
  }
}
