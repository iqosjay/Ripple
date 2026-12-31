package com.roy.android.ripple.modules.chat.message

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.SystemClock
import androidx.core.graphics.withRotation
import androidx.core.graphics.withSave
import com.roy.android.ripple.utils.dpi

internal const val MINUTE_TURN_MS = 2_000L

// Wrap both hands together at twelve revolutions to avoid drift on long uploads.
internal fun minuteDegrees(elapsed: Long) = elapsed % (12 * MINUTE_TURN_MS) * 360f / MINUTE_TURN_MS

internal fun hourDegrees(minute: Float) = 120f + minute / 12f

internal class SendingClockDrawable : Drawable() {
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.style = Paint.Style.STROKE
    this.strokeWidth = 1.4f
    this.strokeCap = Paint.Cap.ROUND
  }
  private val start = SystemClock.uptimeMillis()
  private val frame = Runnable { invalidateSelf() }
  var accepted = false
    set(value) {
      if (field != value) {
        field = value
        invalidateSelf()
      }
    }

  override fun draw(canvas: Canvas) {
    val now = SystemClock.uptimeMillis()
    val moving = isVisible && (Build.VERSION_CODES.O > Build.VERSION.SDK_INT || ValueAnimator.areAnimatorsEnabled())
    val minute = if (moving) { minuteDegrees(now - start) } else { 0f }
    canvas.withSave {
      translate(bounds.exactCenterX(), bounds.exactCenterY())
      scale(bounds.width() / 18f, bounds.height() / 14f)
      if (accepted) {
        // A small check marks durable admission. The clock keeps its phase until commitment.
        drawLine(1.5f, 3.6f, 3.6f, 5.6f, ink)
        drawLine(3.6f, 5.6f, 8.2f, 0.8f, ink)
        translate(-3f, -1.2f)
        scale(0.84f, 0.84f)
      }
      drawCircle(0f, 0f, 5.7f, ink)
      withRotation(minute) { drawLine(0f, 0f, 0f, -3.6f, ink) }
      withRotation(hourDegrees(minute)) { drawLine(0f, 0f, 0f, -2.5f, ink) }
    }
    // Only a drawn receipt requests another frame. A detached row cannot keep a ticker alive.
    unscheduleSelf(frame)
    if (moving) {
      scheduleSelf(frame, now + 32L)
    }
  }

  override fun setVisible(visible: Boolean, restart: Boolean): Boolean {
    if (!visible) {
      unscheduleSelf(frame)
    }
    return super.setVisible(visible, restart)
  }

  override fun getIntrinsicWidth() = 18.dpi
  override fun getIntrinsicHeight() = 14.dpi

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
