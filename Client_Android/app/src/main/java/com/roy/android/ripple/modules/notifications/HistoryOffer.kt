package com.roy.android.ripple.modules.notifications

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import androidx.appcompat.widget.AppCompatImageButton
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpi
import com.google.android.material.R as Material

internal fun historyOffer(context: Context, open: () -> Unit, dismiss: () -> Unit): View {
  val colors = context.palette()
  val start = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    this.setText(R.string.notice_restore)
    this.setTextAppearance(Material.style.TextAppearance_Material3_LabelLarge)
    this.setTextColor(colors.onSecondaryContainer)
    this.gravity = Gravity.START or Gravity.CENTER_VERTICAL
    this.minimumHeight = 48.dpi
    this.setOnClickListener { open() }
  }
  val close = AppCompatImageButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
    this.setImageResource(R.drawable.ic_bar_close)
    this.setColorFilter(colors.onSecondaryContainer)
    this.contentDescription = context.getText(R.string.notice_later)
    this.setOnClickListener { dismiss() }
  }
  return LinearLayout(context).apply {
    this.layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { this.setMargins(12.dpi, 12.dpi, 12.dpi, 4.dpi) }
    this.background = GradientDrawable().apply {
      this.setColor(colors.secondaryContainer)
      this.cornerRadius = 20.dpi.toFloat()
    }
    this.gravity = Gravity.CENTER_VERTICAL
    this.addView(start, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(close, 48.dpi, 48.dpi)
    this.visibility = View.GONE
  }
}
