package com.roy.android.ripple.widgets

import android.content.Context
import android.graphics.Canvas
import android.util.AttributeSet
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.graphics.withScale
import kotlin.math.roundToInt

// Animate the drawable only. The ripple and the 48 dp hit target stay at their normal size.
internal class ActionIcon(context: Context, attrs: AttributeSet?, style: Int) : AppCompatImageButton(context, attrs, style) {
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, androidx.appcompat.R.attr.imageButtonStyle)
  constructor(context: Context) : this(context, null)

  var pop = 1f
    set(value) {
      if (field != value) {
        field = value
        imageAlpha = (255 * value.coerceAtMost(1f)).roundToInt()
        invalidate()
      }
    }

  override fun onDraw(canvas: Canvas) {
    when (pop) {
      0f   -> Unit
      1f   -> super.onDraw(canvas)
      else -> canvas.withScale(pop, pop, width / 2f, height / 2f) { super.onDraw(canvas) }
    }
  }
}
