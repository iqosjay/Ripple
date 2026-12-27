package com.roy.android.ripple.modules.chat.message

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.text.TextUtils
import android.util.AttributeSet
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.SeekBar
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.media.VoicePlaybackDrawable
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import kotlin.math.ceil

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
  var photoOverlay = false
  private var timeline: SeekBar? = null
  private var waveform: Drawable? = null
  private var voiceLabel = 0
  val voiceIcon by lazy(LazyThreadSafetyMode.NONE) { VoicePlaybackDrawable(20.dpi, body.currentTextColor) }

  fun voice(duration: String) {
    val wave = requireNotNull(AppCompatResources.getDrawable(context, R.drawable.ic_voice_wave)).mutate()
    wave.setTint(body.currentTextColor)
    overlayReceipt = false
    waveform = wave
    body.run {
      text = duration
      maxLines = 1
      ellipsize = TextUtils.TruncateAt.END
      compoundDrawablePadding = gap
      setCompoundDrawablesRelativeWithIntrinsicBounds(voiceIcon, null, null, null)
      voiceLabel = compoundPaddingStart + ceil(paint.measureText(duration)).toInt() + 4.dpi
    }
    // Mount once while the holder is being bound. Later playback must not trigger a new layout
    // in a conversation whose visible height has already been reduced by the keyboard.
    playbackBar(false)
    // Tapping the idle waveform should behave exactly like tapping the play icon.
    setOnClickListener { body.performClick() }
  }

  fun clearVoice() {
    if (null == waveform) {
      return
    }
    waveform = null
    body.let {
      it.layoutParams.run {
        width = WRAP_CONTENT
        height = WRAP_CONTENT
      }
      it.maxLines = Int.MAX_VALUE
      it.ellipsize = null
    }
    setOnClickListener(null)
    isClickable = false
  }

  fun playbackBar(playing: Boolean): SeekBar {
    val bar = timeline ?: createBar().also { timeline = it }
    bar.visibility = if (playing) { View.VISIBLE } else { View.INVISIBLE }
    invalidate()
    return bar
  }

  private fun createBar(): SeekBar {
    val tint = ColorStateList.valueOf(context.palette().actionIcon)
    val bar = SeekBar(context).apply {
      this.contentDescription = context.getString(R.string.media_seek)
      this.thumbTintList = tint
      this.progressTintList = tint
      this.setPaddingRelative(12.dpi, 0, 12.dpi, 0)
      this.isFocusableInTouchMode = false
      this.visibility = View.INVISIBLE
    }
    addView(bar, WRAP_CONTENT, WRAP_CONTENT)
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
    if (null != waveform) {
      val slot = voiceSlot(available, voiceLabel, tickWidth, gap, 48.dpi, 108.dpi)
      val metrics = body.paint.fontMetricsInt
      val height = maxOf(48.dpi, body.lineHeight, metrics.bottom - metrics.top, tickHeight)
      val fixedHeight = MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY)
      // TextView treats WRAP_CONTENT as permission to relayout on every elapsed-time update.
      body.layoutParams.run {
        width = slot.label
        this.height = height
      }
      body.measure(MeasureSpec.makeMeasureSpec(slot.label, MeasureSpec.EXACTLY), fixedHeight)
      timeline?.measure(MeasureSpec.makeMeasureSpec(slot.track, MeasureSpec.EXACTLY), fixedHeight)
      setMeasuredDimension(resolveSize(slot.width + horizontal, widthMeasureSpec), resolveSize(height + paddingTop + paddingBottom, heightMeasureSpec))
      return
    }
    var mediaWidth = 0
    var mediaHeight = 0
    if (media.isVisible) {
      val params = media.layoutParams
      mediaWidth = minOf(available, params.width)
      mediaHeight = (params.height * mediaWidth / params.width.coerceAtLeast(1)).coerceAtLeast(1)
      media.measure(MeasureSpec.makeMeasureSpec(mediaWidth, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(mediaHeight, MeasureSpec.EXACTLY))
    }
    // A placeholder or retry must occupy the same slot as the decoded photo.
    if (body.isVisible) {
      if (photoOverlay) {
        body.measure(MeasureSpec.makeMeasureSpec(mediaWidth, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(mediaHeight, MeasureSpec.AT_MOST))
      } else {
        body.measure(atMost, unconstrained)
      }
    }
    val bodyWidth = if (body.isVisible && !photoOverlay) { body.measuredWidth } else { 0 }
    val bodyHeight = if (body.isVisible && !photoOverlay) { body.measuredHeight } else { 0 }
    val together = bodyWidth + gap + tickWidth
    val inline = null != tick && !media.isVisible && 1 == body.lineCount && together <= available
    overlayReceipt = null != tick && photoOverlay && mediaWidth >= tickWidth + gap && mediaHeight > tickHeight + gap
    val w = if (inline) { together } else { maxOf(mediaWidth, bodyWidth, tickWidth) }
    val h = when {
      inline         -> maxOf(bodyHeight, tickHeight)
      overlayReceipt -> mediaHeight
      else           -> mediaHeight + bodyHeight + tickHeight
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
      val y = when {
        photoOverlay    -> paddingTop + (media.measuredHeight - body.measuredHeight) / 2
        media.isVisible -> media.bottom
        else            -> paddingTop
      }
      place(body, y, false)
    }
    val inset = if (overlayReceipt) { 6.dpi } else { 0 }
    val bottomEdge = height - paddingBottom
    val tick = receipt?.takeIf { it.isVisible }
    tick?.let { place(it, bottomEdge - it.measuredHeight - inset, true, inset) }
    val wave = waveform ?: return
    val edge = (tick?.measuredWidth ?: 0).let { if (0 < it) { it + gap } else { 0 } }
    val bar = checkNotNull(timeline)
    place(bar, paddingTop, true, edge)
    val y = paddingTop + (body.measuredHeight - wave.intrinsicHeight) / 2
    wave.setBounds(bar.left, y, bar.right, y + wave.intrinsicHeight)
  }

  override fun dispatchDraw(canvas: Canvas) {
    super.dispatchDraw(canvas)
    if (null != waveform && !(timeline?.isVisible ?: false)) {
      waveform?.draw(canvas)
    }
  }
}
