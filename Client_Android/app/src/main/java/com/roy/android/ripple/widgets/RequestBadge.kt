package com.roy.android.ripple.widgets

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.view.Gravity
import androidx.appcompat.widget.AppCompatTextView
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal class RequestBadge(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : AppCompatTextView(context, attrs, defStyleAttr) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  init {
    isVisible = false
    gravity = Gravity.CENTER
    includeFontPadding = false
    val palette = context.palette()
    setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelSmall)
    minHeight = 16.dpi
    minWidth = 16.dpi
    setPaddingRelative(4.dpi, 1.dpi, 4.dpi, 1.dpi)
    setTextColor(palette.onError)
    background = GradientDrawable().apply {
      this.cornerRadius = 24.dpi.toFloat()
      this.setColor(palette.error)
    }
  }

  private var lastCount = 0

  fun show(count: Int) {
    if (lastCount == count) {
      return
    }
    lastCount = count
    isVisible = 0 != count
    if (!isVisible) {
      return
    }
    val dot = 0 > count
    val diameter = if (dot) { 8.dpi } else { 16.dpi }
    minWidth = diameter
    minHeight = diameter
    setPaddingRelative(if (dot) { 0 } else { 4.dpi }, 1.dpi, if (dot) { 0 } else { 4.dpi }, 1.dpi)
    text = when {
      dot        -> null
      99 < count -> context.getText(R.string.chat_unread_limit)
      else       -> count.toString()
    }
    contentDescription = if (dot) { context.getText(R.string.notice_pending) } else { context.getString(R.string.notice_badge, count) }
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    if (text.isNullOrEmpty()) {
      setMeasuredDimension(8.dpi, 8.dpi)
    } else {
      super.onMeasure(widthMeasureSpec, heightMeasureSpec)
    }
  }
}
