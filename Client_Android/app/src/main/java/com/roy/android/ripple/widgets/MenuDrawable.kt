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
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.utils.dpi
import kotlin.math.abs
import kotlin.math.roundToLong

internal class MenuDrawable : Drawable() {
  enum class Icon { MENU, BACK }

  private val Icon.endpoint: Float
    get() = when (this) {
      Icon.MENU -> 0f
      Icon.BACK -> 1f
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
  private var progress = 0f
    set(value) {
      if (field != value) {
        field = value
        invalidateSelf()
      }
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
    val initial = progress
    val distance = icon.endpoint - initial
    if (!animated || !isVisible || 0f == distance ||
      (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT && !ValueAnimator.areAnimatorsEnabled())
    ) {
      progress = icon.endpoint
      return
    }
    // Reverse from the current geometry without spending a full animation on a partial turn.
    val motion = ValueAnimator.ofFloat(0f, 1f)
    animator = motion
    motion.run {
      duration = (200L * abs(distance)).roundToLong().coerceAtLeast(1L)
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener { progress = initial + distance * it.animatedFraction }
      doOnEnd {
        if (animator === motion) {
          animator = null
          progress = icon.endpoint
        }
      }
      start()
    }
  }

  internal fun setTransition(from: Icon, to: Icon, fraction: Float) {
    // The activity animator already applies its interpolator. Keep the two directions on the same path.
    cancelAnimation()
    icon = to
    progress = from.endpoint + (to.endpoint - from.endpoint) * fraction.coerceIn(0f, 1f)
  }

  private fun cancelAnimation() {
    val motion = animator ?: return
    animator = null
    motion.cancel()
  }

  override fun jumpToCurrentState() {
    cancelAnimation()
    progress = icon.endpoint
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
    canvas.let { target ->
      val saved = target.save()
      target.translate(area.exactCenterX(), area.exactCenterY())
      target.scale(if (View.LAYOUT_DIRECTION_RTL == layoutDirection) { -scale } else { scale }, scale)
      target.rotate(180f * progress)

      // Assemble the arrow pointing right before the half-turn makes it point back.
      val reach = 8f - progress
      val wingX = -8f * (1f - progress)
      val wingY = 5f + 2f * progress
      val gap = 5f * (1f - progress)
      strokes.run {
        rewind()
        moveTo(-reach, 0f)
        lineTo(reach, 0f)
        moveTo(wingX, -wingY)
        lineTo(reach, -gap)
        moveTo(wingX, wingY)
        lineTo(reach, gap)
      }
      target.drawPath(strokes, paint)
      target.restoreToCount(saved)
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
