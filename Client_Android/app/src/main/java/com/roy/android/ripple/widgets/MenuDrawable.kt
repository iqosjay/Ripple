// Adapted from iqosjay/Reader (0bd63052), lib_common/widgets/MenuDrawable.kt.
package com.roy.android.ripple.widgets

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.os.Build
import android.view.View
import androidx.annotation.ColorInt
import androidx.core.animation.doOnEnd
import androidx.core.graphics.withTranslation
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs
import kotlin.math.roundToLong

internal class MenuDrawable : Drawable() {
  enum class Icon(val back: Float, val close: Float) {
    MENU(0f, 0f), BACK(1f, 0f), CLOSE(0f, 1f)
  }

  // The remaining weight belongs to MENU. Every pair shares one path, even on reversal.
  internal class Shape {
    var back = 0f
      private set
    var close = 0f
      private set
    val angle get() = 180f * back + 90f * close
    val bar get() = 8f * (1f - close) - back
    val startX get() = -8f * (1f - back) + 2f * close
    val startY get() = 5f + 2f * back + close
    val endX get() = 8f - back - 2f * close
    val endY get() = 5f * (1f - back) - 11f * close

    fun distance(to: Icon): Float {
      val db = to.back - back
      val dc = to.close - close
      return maxOf(abs(db), abs(dc), abs(db + dc))
    }

    fun interpolate(fromBack: Float, fromClose: Float, to: Icon, fraction: Float) {
      val t = fraction.coerceIn(0f, 1f)
      back = fromBack * (1f - t) + to.back * t
      close = fromClose * (1f - t) + to.close * t
    }
  }

  private val size = 24.dpi
  private val strokes = Path()
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.style = Paint.Style.STROKE
    this.strokeCap = Paint.Cap.ROUND
    this.strokeWidth = 2f
  }
  private var drawableAlpha = 255
  private var animator: ValueAnimator? = null
  private val shape = Shape()

  private fun move(back: Float, close: Float, to: Icon, fraction: Float) {
    shape.interpolate(back, close, to, fraction)
    invalidateSelf()
  }

  var icon = Icon.MENU
    private set

  @get:ColorInt
  var iconColor = Color.BLACK
    set(value) {
      if (field != value) {
        field = value
        updateColor()
      }
    }

  fun setIcon(icon: Icon, animated: Boolean = true) {
    if (animated && this.icon == icon && null != animator) {
      return
    }
    cancelAnimation()
    this.icon = icon
    val back = shape.back
    val close = shape.close
    val distance = shape.distance(icon)
    if (!animated || !isVisible || 0f == distance ||
      (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT && !ValueAnimator.areAnimatorsEnabled())
    ) {
      move(0f, 0f, icon, 1f)
      return
    }
    // Reverse from the current geometry without spending a full animation on a partial turn.
    val motion = ValueAnimator.ofFloat(0f, 1f)
    animator = motion
    motion.run {
      duration = (200L * distance).roundToLong().coerceAtLeast(1L)
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener { move(back, close, icon, it.animatedFraction) }
      doOnEnd {
        if (animator === motion) {
          animator = null
          move(0f, 0f, icon, 1f)
        }
      }
      start()
    }
  }

  internal fun setTransition(from: Icon, to: Icon, fraction: Float) {
    // The activity animator already applies its interpolator. Keep the two directions on the same path.
    cancelAnimation()
    icon = to
    move(from.back, from.close, to, fraction)
  }

  private fun cancelAnimation() {
    val motion = animator ?: return
    animator = null
    motion.cancel()
  }

  override fun jumpToCurrentState() {
    cancelAnimation()
    move(0f, 0f, icon, 1f)
  }

  override fun setVisible(visible: Boolean, restart: Boolean): Boolean {
    if (!visible && null != animator) {
      jumpToCurrentState()
    }
    return super.setVisible(visible, restart)
  }

  override fun draw(canvas: Canvas) {
    val area = bounds
    if (area.isEmpty) {
      return
    }
    // In a 24-unit viewport the two round caps add one unit at each end of an 18-unit bar.
    val scale = minOf(area.width(), area.height()) / 24f
    canvas.withTranslation(area.exactCenterX(), area.exactCenterY()) {
      scale(if (View.LAYOUT_DIRECTION_RTL == layoutDirection) { -scale } else { scale }, scale)
      rotate(shape.angle)
      strokes.run {
        rewind()
        if (0f < shape.bar) {
          moveTo(-shape.bar, 0f)
          lineTo(shape.bar, 0f)
        }
        moveTo(shape.startX, -shape.startY)
        lineTo(shape.endX, -shape.endY)
        moveTo(shape.startX, shape.startY)
        lineTo(shape.endX, shape.endY)
      }
      drawPath(strokes, paint)
    }
  }

  override fun onLayoutDirectionChanged(layoutDirection: Int): Boolean {
    invalidateSelf()
    return true
  }

  override fun getIntrinsicWidth() = size
  override fun getIntrinsicHeight() = size
  override fun getAlpha() = drawableAlpha

  override fun setAlpha(alpha: Int) {
    drawableAlpha = alpha.coerceIn(0, 255)
    updateColor()
  }

  private fun updateColor() {
    paint.run {
      color = iconColor
      alpha = (Color.alpha(iconColor) * drawableAlpha + 127) / 255
    }
    invalidateSelf()
  }

  override fun getColorFilter(): ColorFilter? = paint.colorFilter

  override fun setColorFilter(colorFilter: ColorFilter?) {
    paint.colorFilter = colorFilter
    invalidateSelf()
  }

  @Suppress("OVERRIDE_DEPRECATION")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
