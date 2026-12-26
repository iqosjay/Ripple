package com.roy.android.ripple.modules.chat.message

import android.content.Context
import android.content.res.ColorStateList
import android.util.AttributeSet
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.media.VoicePlaybackDrawable
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

// Receipts belong to individual messages. The grouped time label lives outside the bubble.
internal class ChatBubble(context: Context, attrs: AttributeSet?, style: Int, res: Int) : FrameLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private lateinit var media: ImageView
  private lateinit var body: TextView
  private var receipt: ImageView? = null
  private val gap = 6.dpi
  private var overlayReceipt = false
  private var timeline: SeekBar? = null
  val voiceIcon by lazy(LazyThreadSafetyMode.NONE) { VoicePlaybackDrawable(20.dpi, context.palette().text) }

  fun playbackBar(): SeekBar {
    timeline?.let { return it }
    val tint = ColorStateList.valueOf(context.palette().actionIcon)
    val bar = SeekBar(context).apply {
      this.contentDescription = context.getString(R.string.media_seek)
      this.thumbTintList = tint
      this.progressTintList = tint
      this.isVisible = false
    }
    addView(bar, WRAP_CONTENT, WRAP_CONTENT)
    timeline = bar
    return bar
  }

  fun content(photo: ImageView, message: TextView, tick: ImageView?) {
    media = photo
    body = message
    receipt = tick
    addView(media, WRAP_CONTENT, WRAP_CONTENT)
    addView(body, WRAP_CONTENT, WRAP_CONTENT)
    if (null != tick) {
      addView(tick, WRAP_CONTENT, WRAP_CONTENT)
    }
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    val horizontal = paddingLeft + paddingRight
    val available = (MeasureSpec.getSize(widthMeasureSpec) - horizontal).coerceAtLeast(1)
    val atMost = MeasureSpec.makeMeasureSpec(available, MeasureSpec.AT_MOST)
    val unconstrained = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)
    val tick = receipt?.takeIf { it.isVisible }
    tick?.measure(atMost, unconstrained)
    val tickWidth = tick?.measuredWidth ?: 0
    val tickHeight = tick?.measuredHeight ?: 0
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
    val together = bodyWidth + gap + tickWidth
    val inline = null != tick && !media.isVisible && 1 == body.lineCount && together <= available
    overlayReceipt = null != tick && media.isVisible && !body.isVisible && mediaWidth >= tickWidth + gap && mediaHeight > tickHeight + gap
    val w = if (inline) { together } else { maxOf(mediaWidth, bodyWidth, tickWidth) }
    val h = when {
      inline         -> maxOf(bodyHeight, tickHeight)
      overlayReceipt -> mediaHeight
      else           -> mediaHeight + bodyHeight + tickHeight
    }
    val bar = timeline?.takeIf { it.isVisible }
    val width = if (null == bar) { w } else { maxOf(w, minOf(208.dpi, available)) }
    bar?.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(48.dpi, MeasureSpec.EXACTLY))
    val height = h + (bar?.measuredHeight ?: 0)
    setMeasuredDimension(resolveSize(width + horizontal, widthMeasureSpec), resolveSize(height + paddingTop + paddingBottom, heightMeasureSpec))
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
    val inset = if (overlayReceipt) { 6.dpi } else { 0 }
    val bar = timeline?.takeIf { it.isVisible }
    val bottomEdge = height - paddingBottom - (bar?.measuredHeight ?: 0)
    receipt?.takeIf { it.isVisible }?.let {
      place(it, bottomEdge - it.measuredHeight - inset, true, inset)
    }
    if (null != bar) {
      place(bar, bottomEdge, false)
    }
  }
}
