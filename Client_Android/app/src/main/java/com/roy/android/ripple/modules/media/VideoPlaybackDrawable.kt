package com.roy.android.ripple.modules.media

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.withSave
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.IconProgress

internal class VideoPlaybackDrawable : Drawable() {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.color = Color.WHITE
    this.style = Paint.Style.FILL_AND_STROKE
    this.strokeJoin = Paint.Join.ROUND
    this.strokeWidth = 1.2f
  }
  private val glyph = Path()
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
    // Two adjoining pieces of the triangle separate and straighten into parallel bars.
    val t = fraction
    val middle = 4f + 3.5f * t
    val end = 7.5f * t
    glyph.run {
      rewind()
      moveTo(-5.5f - t, -8f + .5f * t)
      lineTo(1.5f - 4f * t, -middle)
      lineTo(1.5f - 4f * t, middle)
      lineTo(-5.5f - t, 8f - .5f * t)
      close()
      moveTo(1.5f + t, -middle)
      lineTo(8.5f - 2f * t, -end)
      lineTo(8.5f - 2f * t, end)
      lineTo(1.5f + t, middle)
      close()
    }
    canvas.withSave {
      translate(bounds.exactCenterX(), bounds.exactCenterY())
      scale(bounds.width() / 24f, bounds.height() / 24f)
      drawPath(glyph, paint)
    }
  }

  override fun getIntrinsicWidth() = 34.dpi
  override fun getIntrinsicHeight() = 34.dpi

  override fun setAlpha(alpha: Int) {
    paint.alpha = alpha
    invalidateSelf()
  }

  override fun setColorFilter(filter: ColorFilter?) {
    paint.colorFilter = filter
    invalidateSelf()
  }

  @Deprecated("Deprecated in Android")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
