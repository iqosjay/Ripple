package com.roy.android.ripple.modules.media

import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.withSave
import com.roy.android.ripple.widgets.IconProgress

internal class VoicePlaybackDrawable(private val size: Int, color: Int) : Drawable() {
  private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = color
    this.style = Paint.Style.FILL_AND_STROKE
    this.strokeWidth = 1.4f
    this.strokeJoin = Paint.Join.ROUND
  }
  private val shape = Path()
  private var fraction = 0f
  private val transition = IconProgress {
    fraction = it
    invalidateSelf()
  }

  fun playing(active: Boolean, animate: Boolean) {
    transition.change(active, animate)
  }

  override fun jumpToCurrentState() {
    transition.finish()
  }

  override fun draw(canvas: Canvas) {
    val t = fraction
    // Split the play tip into the two right corners as the shape turns.
    val left = -5f - 2f * t
    val right = 9f - 2f * t
    shape.run {
      rewind()
      moveTo(left, -8f + t)
      lineTo(right, -7f * t)
      lineTo(right, 7f * t)
      lineTo(left, 8f - t)
      close()
    }
    canvas.withSave {
      translate(bounds.exactCenterX(), bounds.exactCenterY())
      scale(bounds.width() / 24f, bounds.height() / 24f)
      rotate(180f * t)
      drawPath(shape, ink)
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
