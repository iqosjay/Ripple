package com.roy.android.ripple.widgets

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.Gravity
import androidx.appcompat.widget.AppCompatTextView
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.utils.dpi

internal class RequestBadge(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : AppCompatTextView(context, attrs, defStyleAttr) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  init {
    isVisible = false
    gravity = Gravity.CENTER
    includeFontPadding = false
    textSize = 11f
    minHeight = 18.dpi
    minWidth = 18.dpi
    setPaddingRelative(4.dpi, 1.dpi, 4.dpi, 1.dpi)
    setTextColor(Color.WHITE)
    typeface = Typeface.DEFAULT_BOLD
    background = GradientDrawable().apply {
      this.cornerRadius = 24.dpi.toFloat()
      this.setColor(0xFFD32F2F.toInt())
    }
  }

  fun show(count: Int) {
    isVisible = 0 < count
    if (isVisible) {
      text = if (99 < count) { context.getText(R.string.chat_unread_limit) } else { count.toString() }
      contentDescription = context.getString(R.string.contact_badge, count)
    }
  }
}
