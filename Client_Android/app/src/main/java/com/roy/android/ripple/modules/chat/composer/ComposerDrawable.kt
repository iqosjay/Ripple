package com.roy.android.ripple.modules.chat.composer

import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.withSave
import com.roy.android.ripple.modules.chat.recording.RecordModeDrawable
import com.roy.android.ripple.widgets.IconProgress
import kotlin.math.abs
import kotlin.math.roundToInt

// The send arrow owns its paint. The recording icon's fading alpha must never hide the entire button.
internal class SendDrawable(private val mode: RecordModeDrawable, private val diameter: Int, fillColor: Int, color: Int) : Drawable(), Drawable.Callback {
  private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = fillColor }
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }
  private val arrow = Path().apply {
    this.moveTo(3f, 3f)
    this.lineTo(22f, 12f)
    this.lineTo(3f, 21f)
    this.lineTo(4f, 13f)
    this.lineTo(15f, 12f)
    this.lineTo(4f, 11f)
    this.close()
  }
  private var opacity = 255
  private var progress = 0f
  val transition = IconProgress {
    progress = it
    updateAlpha()
  }

  init {
    mode.callback = this
  }

  private fun updateAlpha() {
    ink.alpha = (opacity * progress).roundToInt()
    fill.alpha = ink.alpha
    mode.alpha = opacity - ink.alpha
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    val centerX = bounds.exactCenterX()
    val centerY = bounds.exactCenterY()
    if (1f > progress) {
      canvas.withSave {
        val weight = 1f - 0.42f * progress
        scale(weight, weight, centerX, centerY)
        mode.draw(canvas)
      }
    }
    if (0f < progress) {
      canvas.withSave {
        val weight = 0.58f + 0.42f * progress
        translate(centerX, centerY)
        drawCircle(0f, 0f, bounds.width() * 0.5f * weight, fill)
        scale(weight * mode.intrinsicWidth / 24f, weight * mode.intrinsicHeight / 24f)
        translate(-12f, -12f)
        drawPath(arrow, ink)
      }
    }
  }

  override fun onBoundsChange(bounds: android.graphics.Rect) {
    val x = bounds.centerX() - mode.intrinsicWidth / 2
    val y = bounds.centerY() - mode.intrinsicHeight / 2
    mode.setBounds(x, y, x + mode.intrinsicWidth, y + mode.intrinsicHeight)
  }

  override fun getIntrinsicWidth() = diameter
  override fun getIntrinsicHeight() = diameter
  override fun getAlpha() = opacity
  override fun setAlpha(alpha: Int) {
    opacity = alpha
    updateAlpha()
  }

  override fun setColorFilter(filter: ColorFilter?) {
    mode.colorFilter = filter
    fill.colorFilter = filter
    ink.colorFilter = filter
    invalidateSelf()
  }

  override fun invalidateDrawable(who: Drawable) = invalidateSelf()
  override fun scheduleDrawable(who: Drawable, what: Runnable, time: Long) = scheduleSelf(what, time)
  override fun unscheduleDrawable(who: Drawable, what: Runnable) = unscheduleSelf(what)

  @Deprecated("Deprecated in Android")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}

internal class EmojiKeyboardDrawable(private val size: Int, color: Int) : Drawable() {
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = color
    this.strokeCap = Paint.Cap.ROUND
    this.strokeWidth = 1.9f
  }
  private val smile = Path()
  private var progress = 0f
  val transition = IconProgress {
    progress = it
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    val t = progress
    val radius = 9f - 7f * t
    canvas.withSave {
      translate(bounds.left.toFloat(), bounds.top.toFloat())
      scale(bounds.width() / 24f, bounds.height() / 24f)
      ink.style = Paint.Style.STROKE
      drawRoundRect(3f - t, 3f + 2f * t, 21f + t, 21f - 2f * t, radius, radius, ink)
      smile.rewind()
      smile.moveTo(8f, 14f + 2f * t)
      smile.quadTo(12f, 19f - 3f * t, 16f, 14f + 2f * t)
      drawPath(smile, ink)
      ink.style = Paint.Style.FILL
      for (row in 0..1) {
        for (column in -2..2) {
          val eye = 0 == row && 1 == abs(column)
          val r = if (eye) { 1.25f - 0.35f * t } else { 0.9f * t }
          val x = 12f + 3f * column
          val y = 10f + (row * 3.5f - 1.5f) * t
          drawRoundRect(x - r, y - r, x + r, y + r, radius * (1f - t), radius * (1f - t), ink)
        }
      }
    }
  }

  override fun getIntrinsicWidth() = size
  override fun getIntrinsicHeight() = size
  override fun setAlpha(alpha: Int) {
    ink.alpha = alpha
    invalidateSelf()
  }

  override fun setColorFilter(filter: ColorFilter?) {
    ink.colorFilter = filter
    invalidateSelf()
  }

  @Deprecated("Deprecated in Android")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
