package com.roy.android.ripple.modules.main

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.text.TextPaint
import android.text.TextUtils
import android.util.AttributeSet
import android.util.TypedValue
import android.view.View
import androidx.core.graphics.withClip
import androidx.core.graphics.withRotation
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.widgets.IconProgress
import kotlin.math.hypot

internal class ArchivePullIndicator(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val colors = context.palette()
  private val pull = context.getString(R.string.dialogs_pull)
  private val release = context.getString(R.string.dialogs_release)
  private val text = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
    this.textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 14f, resources.displayMetrics)
    this.textAlign = Paint.Align.CENTER
  }
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.strokeWidth = 1.8.dpf
    this.strokeCap = Paint.Cap.ROUND
  }
  private val mask = Path()
  private var pullLabel = pull
  private var releaseLabel = release
  private var extent = 0f
  private var fraction = 0f
  private val transition = IconProgress {
    fraction = it
    invalidate()
  }

  init {
    visibility = INVISIBLE
    accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
  }

  fun show(offset: Float, ready: Boolean) {
    extent = offset
    val label = if (ready) { release } else { pull }
    if (contentDescription != label) {
      contentDescription = label
      transition.change(ready, true)
    }
    visibility = VISIBLE
    translationY = offset - height
    invalidate()
  }

  fun reset() {
    animate().cancel()
    visibility = INVISIBLE
    alpha = 1f
    transition.change(false, false)
    transition.finish()
    contentDescription = null
  }

  override fun onDetachedFromWindow() {
    reset()
    super.onDetachedFromWindow()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    val space = (w - 120.dpf).coerceAtLeast(0f)
    pullLabel = TextUtils.ellipsize(pull, text, space, TextUtils.TruncateAt.END).toString()
    releaseLabel = TextUtils.ellipsize(release, text, space, TextUtils.TruncateAt.END).toString()
  }

  override fun onDraw(canvas: Canvas) {
    // Keep the arrow on the avatar axis and the label close to the first row as the gap grows.
    val x = if (LAYOUT_DIRECTION_RTL == layoutDirection) { width - 40.dpf } else { 40.dpf }
    val y = height - minOf(extent / 2f, 18.dpf)
    if (1f > fraction) {
      drawLayer(canvas, x, y, colors.containerHigh, colors.text)
    }
    if (0f < fraction) {
      mask.rewind()
      mask.addCircle(x, y, fraction * hypot(maxOf(x, width - x), height.toFloat()), Path.Direction.CW)
      canvas.withClip(mask) {
        drawLayer(this, x, y, colors.action, colors.onAction)
      }
    }
  }

  private fun drawLayer(canvas: Canvas, x: Float, y: Float, background: Int, foreground: Int) {
    canvas.drawColor(background)
    val radius = 10.dpf
    ink.run {
      style = Paint.Style.FILL
      color = foreground
      alpha = 46
    }
    canvas.drawRoundRect(x - radius, minOf(height - extent + 8.dpf, y - radius), x + radius, y + radius, radius, radius, ink)
    ink.color = foreground
    canvas.drawCircle(x, y, radius, ink)
    ink.color = background
    canvas.withRotation(180f * fraction, x, y) {
      drawLine(x, y - 5.dpf, x, y + 5.dpf, ink)
      drawLine(x - 4.dpf, y + 1.dpf, x, y + 5.dpf, ink)
      drawLine(x + 4.dpf, y + 1.dpf, x, y + 5.dpf, ink)
    }
    text.color = foreground
    val baseline = y - (text.ascent() + text.descent()) / 2f
    text.alpha = (255 * (1f - fraction)).toInt()
    canvas.drawText(pullLabel, width / 2f, baseline - fraction * 10.dpf, text)
    text.alpha = (255 * fraction).toInt()
    canvas.drawText(releaseLabel, width / 2f, baseline + (1f - fraction) * 10.dpf, text)
  }
}
