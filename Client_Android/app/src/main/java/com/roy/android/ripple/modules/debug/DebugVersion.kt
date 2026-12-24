package com.roy.android.ripple.modules.debug

import android.content.Context
import android.os.SystemClock
import android.view.Gravity
import android.widget.TextView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal class DebugVersion(context: Context, requestDebug: () -> Unit) {
  private val counter = DebugTapCounter()
  val label = TextView(context).apply {
    val version = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    this.text = context.getString(R.string.drawer_version, context.getString(R.string.app_name), version)
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
    this.setTextColor(context.palette().muted)
    this.minHeight = 48.dpi
    this.gravity = Gravity.CENTER_VERTICAL or Gravity.END
    this.setOnClickListener {
      if (counter.tap(SystemClock.elapsedRealtime())) {
        requestDebug()
      }
    }
  }

  fun reset() = counter.reset()
}
