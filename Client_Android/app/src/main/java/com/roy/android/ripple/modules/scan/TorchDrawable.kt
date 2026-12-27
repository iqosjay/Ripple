package com.roy.android.ripple.modules.scan

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withTranslation
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs
import kotlin.math.roundToInt

internal class TorchDrawable : Drawable() {
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.strokeWidth = 1.8f
    this.strokeCap = Paint.Cap.ROUND
    this.strokeJoin = Paint.Join.ROUND
  }
  private val body = Path().apply {
    this.moveTo(9f, 10f)
    this.lineTo(23f, 10f)
    this.lineTo(23f, 13f)
    this.lineTo(20f, 17f)
    this.lineTo(20f, 27f)
    this.quadTo(20f, 29f, 18f, 29f)
    this.lineTo(14f, 29f)
    this.quadTo(12f, 29f, 12f, 27f)
    this.lineTo(12f, 17f)
    this.lineTo(9f, 13f)
    this.close()
  }
  private var opacity = 255
  private var progress = 0f
  private var target = 0f
  private val motion = ValueAnimator().apply {
    this.interpolator = FastOutSlowInInterpolator()
    this.addUpdateListener {
      progress = it.animatedValue as Float
      invalidateSelf()
    }
  }

  fun show(on: Boolean, animate: Boolean) {
    val next = if (on) { 1f } else { 0f }
    if (next == target && animate) {
      return
    }
    target = next
    motion.cancel()
    if (!animate || target == progress) {
      jumpToCurrentState()
      return
    }
    motion.run {
      setFloatValues(progress, target)
      duration = (220f * abs(target - progress)).roundToInt().toLong()
      start()
    }
  }

  override fun jumpToCurrentState() {
    motion.cancel()
    progress = target
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    val size = minOf(bounds.width(), bounds.height()) / 32f
    val beam = ((progress - .2f) / .8f).coerceIn(0f, 1f)
    canvas.withTranslation(bounds.exactCenterX() - 16f * size, bounds.exactCenterY() - 16f * size) {
      scale(size, size)
      ink.style = Paint.Style.STROKE
      ink.color = Color.WHITE
      ink.alpha = opacity
      drawPath(body, ink)
      drawLine(9f, 13f, 23f, 13f, ink)
      ink.style = Paint.Style.FILL
      ink.color = ColorUtils.blendARGB(Color.WHITE, 0xffffe195.toInt(), beam)
      ink.alpha = opacity
      drawCircle(16f, 24f - 4f * progress, 1.6f, ink)
      ink.alpha = (opacity * beam).roundToInt()
      drawRoundRect(9f, 9f, 23f, 12.5f, 1f, 1f, ink)
      drawLine(16f, 6f, 16f, 6f - 4f * beam, ink)
      drawLine(11f, 6.5f, 11f - 2.4f * beam, 6.5f - 3f * beam, ink)
      drawLine(21f, 6.5f, 21f + 2.4f * beam, 6.5f - 3f * beam, ink)
    }
  }

  override fun getIntrinsicWidth() = 32.dpi
  override fun getIntrinsicHeight() = 32.dpi
  override fun getAlpha() = opacity

  override fun setAlpha(alpha: Int) {
    opacity = alpha
    invalidateSelf()
  }

  override fun setColorFilter(colorFilter: ColorFilter?) {
    ink.colorFilter = colorFilter
    invalidateSelf()
  }

  @Deprecated("Deprecated by the platform")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
