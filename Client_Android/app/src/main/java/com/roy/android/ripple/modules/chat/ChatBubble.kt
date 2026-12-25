package com.roy.android.ripple.modules.chat

import android.content.Context
import android.util.AttributeSet
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.TextView
import androidx.core.view.isVisible
import com.roy.android.ripple.utils.dpi

// Keep short messages and their receipt on one line without reserving timestamp space on every text line.
internal class ChatBubble(context: Context, attrs: AttributeSet?, style: Int, res: Int) : FrameLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private lateinit var media: ImageView
  private lateinit var body: TextView
  private lateinit var stamp: TextView
  private val gap = 12.dpi
  private var overlayStamp = false

  fun content(photo: ImageView, message: TextView, time: TextView) {
    media = photo
    body = message
    stamp = time
    addView(media, WRAP_CONTENT, WRAP_CONTENT)
    addView(body, WRAP_CONTENT, WRAP_CONTENT)
    addView(stamp, WRAP_CONTENT, WRAP_CONTENT)
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    val horizontal = paddingLeft + paddingRight
    val available = (MeasureSpec.getSize(widthMeasureSpec) - horizontal).coerceAtLeast(1)
    val atMost = MeasureSpec.makeMeasureSpec(available, MeasureSpec.AT_MOST)
    val unconstrained = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)
    stamp.measure(atMost, unconstrained)
    if (body.isVisible) {
      body.measure(atMost, unconstrained)
    }
    val bodyWidth = if (body.isVisible) { body.measuredWidth } else { 0 }
    val bodyHeight = if (body.isVisible) { body.measuredHeight } else { 0 }
    var mediaWidth = 0
    var mediaHeight = 0
    if (media.isVisible) {
      val params = media.layoutParams
      mediaWidth = minOf(available, params.width)
      mediaHeight = (params.height * mediaWidth / params.width.coerceAtLeast(1)).coerceAtLeast(1)
      media.measure(MeasureSpec.makeMeasureSpec(mediaWidth, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(mediaHeight, MeasureSpec.EXACTLY))
    }
    val together = bodyWidth + gap + stamp.measuredWidth
    val inline = !media.isVisible && 1 == body.lineCount && together <= available
    overlayStamp = media.isVisible && !body.isVisible && mediaWidth >= stamp.measuredWidth + gap && mediaHeight > stamp.measuredHeight + gap
    val w = if (inline) { together } else { maxOf(mediaWidth, bodyWidth, stamp.measuredWidth) }
    val h = when {
      inline       -> maxOf(bodyHeight, stamp.measuredHeight)
      overlayStamp -> mediaHeight
      else         -> mediaHeight + bodyHeight + stamp.measuredHeight
    }
    setMeasuredDimension(resolveSize(w + horizontal, widthMeasureSpec), resolveSize(h + paddingTop + paddingBottom, heightMeasureSpec))
  }

  override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
    val rtl = LAYOUT_DIRECTION_RTL == layoutDirection
    fun place(child: View, y: Int, end: Boolean, inset: Int = 0) {
      val x = if (end != rtl) { width - paddingRight - child.measuredWidth - inset } else { paddingLeft + inset }
      child.layout(x, y, x + child.measuredWidth, y + child.measuredHeight)
    }
    if (media.isVisible) {
      place(media, paddingTop, false)
    }
    if (body.isVisible) {
      place(body, if (media.isVisible) { media.bottom } else { paddingTop }, false)
    }
    val inset = if (overlayStamp) { 6.dpi } else { 0 }
    place(stamp, height - paddingBottom - stamp.measuredHeight - inset, true, inset)
  }
}
