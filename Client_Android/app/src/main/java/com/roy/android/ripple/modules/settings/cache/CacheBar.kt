package com.roy.android.ripple.modules.settings.cache

import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import androidx.core.graphics.withSave
import com.roy.android.ripple.modules.storage.CacheKind

internal class CacheBar(private val track: Int, private val colors: Map<CacheKind, Int>) : Drawable() {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
  private val mask = Path()
  private val fractions = FloatArray(CacheKind.entries.size)

  fun update(bytes: LongArray, total: Long) {
    val scale = maxOf(total, bytes.sum(), 1L)
    for (i in bytes.indices) {
      fractions[i] = bytes[i].toFloat() / scale
    }
    invalidateSelf()
  }

  override fun draw(canvas: Canvas) {
    val width = bounds.width().toFloat()
    val height = bounds.height().toFloat()
    val radius = height / 2f
    mask.rewind()
    mask.addRoundRect(0f, 0f, width, height, radius, radius, Path.Direction.CW)
    canvas.withSave {
      translate(bounds.left.toFloat(), bounds.top.toFloat())
      clipPath(mask)
      drawColor(track)
      var left = 0f
      for (kind in CacheKind.entries) {
        val right = left + width * fractions[kind.ordinal]
        if (right > left) {
          paint.color = colors.getValue(kind)
          drawRect(left, 0f, right, height, paint)
          left = right
        }
      }
    }
  }

  override fun setAlpha(alpha: Int) {
    paint.alpha = alpha
    invalidateSelf()
  }

  override fun setColorFilter(colorFilter: ColorFilter?) {
    paint.colorFilter = colorFilter
    invalidateSelf()
  }

  @Deprecated("Deprecated in Android")
  override fun getOpacity() = PixelFormat.TRANSLUCENT
}
