package com.roy.android.ripple.modules.chat

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.graphics.drawable.LayerDrawable
import android.view.animation.PathInterpolator
import androidx.core.graphics.withSave
import kotlin.math.abs
import kotlin.math.roundToInt

internal class IconProgress(private val applyValue: (Float) -> Unit) {
  private var value = 0f
  private var target = 0f
  private val animator = ValueAnimator().apply {
    this.interpolator = PathInterpolator(0.4f, 0f, 0.2f, 1f)
    this.addUpdateListener {
      value = it.animatedValue as Float
      applyValue(value)
    }
  }

  fun change(active: Boolean, animate: Boolean) {
    val next = if (active) { 1f } else { 0f }
    if (next == target) {
      return
    }
    target = next
    animator.cancel()
    if (!animate) {
      finish()
      return
    }
    animator.run {
      setFloatValues(value, next)
      duration = (210 * abs(next - value)).toLong()
      start()
    }
  }

  fun finish() {
    animator.cancel()
    value = target
    applyValue(value)
  }
}

internal class SendDrawable(private val mode: RecordModeDrawable, private val send: Drawable) : LayerDrawable(arrayOf(mode, send)) {
  private var progress = 0f
  val transition = IconProgress {
    progress = it
    send.alpha = (255 * it).roundToInt()
    mode.alpha = 255 - send.alpha
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    fun layer(icon: Drawable, weight: Float) {
      if (0f < weight) {
        val scale = 0.58f + 0.42f * weight
        canvas.withSave {
          scale(scale, scale, bounds.exactCenterX(), bounds.exactCenterY())
          icon.draw(canvas)
        }
      }
    }
    layer(mode, 1f - progress)
    layer(send, progress)
  }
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
