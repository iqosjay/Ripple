package com.roy.android.ripple.modules.chat.recording

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.view.animation.PathInterpolator
import androidx.core.graphics.withSave
import kotlin.math.abs
import kotlin.math.roundToInt

internal class RecordModeDrawable(private val size: Int, color: Int) : Drawable() {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = color
    this.strokeCap = Paint.Cap.ROUND
    this.strokeJoin = Paint.Join.ROUND
  }
  private val lens = Path().apply {
    this.moveTo(17.5f, 9.5f)
    this.lineTo(21f, 7f)
    this.quadTo(22f, 6.3f, 22f, 7.7f)
    this.lineTo(22f, 16.3f)
    this.quadTo(22f, 17.7f, 21f, 17f)
    this.lineTo(17.5f, 14.5f)
    this.close()
  }
  private val animation = ValueAnimator().apply {
    this.interpolator = PathInterpolator(0.4f, 0f, 0.2f, 1f)
    this.addUpdateListener {
      progress = it.animatedValue as Float
      invalidateSelf()
    }
  }
  private var opacity = 255
  private var progress = 0f
  private var target = 0f

  fun setVideo(video: Boolean, animate: Boolean) {
    val next = if (video) { 1f } else { 0f }
    if (target == next) {
      return
    }
    target = next
    animation.cancel()
    if (!animate) {
      jumpToCurrentState()
      return
    }
    animation.run {
      setFloatValues(progress, target)
      duration = (240 * abs(progress - target)).toLong()
      start()
    }
  }

  override fun jumpToCurrentState() {
    animation.cancel()
    progress = target
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    val t = progress
    val mic = 1f - t
    canvas.withSave {
      translate(bounds.left.toFloat(), bounds.top.toFloat())
      scale(bounds.width() / 24f, bounds.height() / 24f)
      // The capsule becomes the camera body while its stand retracts and the lens extends.
      paint.style = Paint.Style.FILL
      paint.alpha = opacity
      drawRoundRect(8f - 6f * t, 2f + 3f * t, 16f, 14f + 5f * t, 4f - t, 4f - t, paint)
      if (0f < mic) {
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 2f
        paint.alpha = (opacity * mic).roundToInt()
        drawArc(5f, 4f, 19f, 18f, 90f * t, 180f * mic, false, paint)
        drawLine(12f, 18f, 12f, 18f + 3f * mic, paint)
      }
      if (0f < t) {
        paint.style = Paint.Style.FILL
        paint.alpha = (opacity * t).roundToInt()
        scale(t, t, 17.5f, 12f)
        drawPath(lens, paint)
      }
    }
  }

  override fun setColorFilter(filter: ColorFilter?) {
    paint.colorFilter = filter
    invalidateSelf()
  }

  override fun setAlpha(alpha: Int) {
    opacity = alpha
    invalidateSelf()
  }

  override fun getAlpha() = opacity
  override fun getIntrinsicWidth() = size
  override fun getIntrinsicHeight() = size

  @Deprecated("Deprecated in Android")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
