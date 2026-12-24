// Adapted from iqosjay/Reader (0bd63052), modules/theme/DayNightDrawable.kt.
package com.roy.android.ripple.modules.theme

import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.withSave
import com.roy.android.ripple.widgets.dpi
import kotlin.math.cos

internal class DayNightDrawable(showSun: Boolean) : Drawable() {
  private val size = 24.dpi
  private val crescent = Path()
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.strokeCap = Paint.Cap.ROUND
  }
  private var tint: ColorStateList? = null
  private var drawableAlpha = 255
  var sunFraction = if (showSun) { 1f } else { 0f }
    set(value) {
      if (field != value) {
        field = value
        invalidateSelf()
      }
    }

  override fun draw(canvas: Canvas) {
    val area = bounds
    if (area.isEmpty) {
      return
    }
    val scale = minOf(area.width(), area.height()) / 24f
    val moon = 1f - sunFraction
    val radius = 5f + 4.5f * moon
    canvas.withSave {
      translate(area.exactCenterX(), area.exactCenterY())
      scale(scale, scale)
      rotate(-45f)
      paint.style = Paint.Style.FILL
      if (0f == moon) {
        drawCircle(0f, 0f, radius, paint)
      } else {
        // Equal-radius arcs meet at the two tips, keeping the cutout transparent over the reveal.
        val angle = 58f * moon
        val offset = 2f * radius * cos(Math.toRadians(angle.toDouble())).toFloat()
        crescent.run {
          rewind()
          arcTo(-radius, -radius, radius, radius, angle, 360f - 2f * angle, true)
          arcTo(offset - radius, -radius, offset + radius, radius, 180f + angle, -2f * angle, false)
          close()
        }
        drawPath(crescent, paint)
      }
      val rays = (1f - 2f * moon).coerceAtLeast(0f)
      if (0f < rays) {
        paint.run {
          style = Paint.Style.STROKE
          strokeWidth = 2f * rays
        }
        rotate(45f * rays)
        val inner = radius + 3f * rays
        repeat(8) {
          drawLine(inner, 0f, inner + 2f * rays, 0f, paint)
          rotate(45f)
        }
      }
    }
  }

  override fun getIntrinsicWidth() = size
  override fun getIntrinsicHeight() = size
  override fun getAlpha() = drawableAlpha

  override fun setAlpha(alpha: Int) {
    drawableAlpha = alpha.coerceIn(0, 255)
    onStateChange(state)
  }

  override fun setTintList(tint: ColorStateList?) {
    this.tint = tint
    onStateChange(state)
  }

  override fun isStateful() = tint?.isStateful ?: false

  override fun onStateChange(state: IntArray): Boolean {
    val color = tint?.let { it.getColorForState(state, it.defaultColor) } ?: Color.BLACK
    paint.let {
      val previous = it.color
      it.color = color
      it.alpha = (Color.alpha(color) * drawableAlpha + 127) / 255
      if (previous == it.color) {
        return false
      }
    }
    invalidateSelf()
    return true
  }

  override fun getColorFilter(): ColorFilter? = paint.colorFilter

  override fun setColorFilter(colorFilter: ColorFilter?) {
    paint.colorFilter = colorFilter
    invalidateSelf()
  }

  @Suppress("OVERRIDE_DEPRECATION")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
