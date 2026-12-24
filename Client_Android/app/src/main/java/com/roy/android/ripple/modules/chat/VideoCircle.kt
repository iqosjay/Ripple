package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.GradientDrawable
import android.util.AttributeSet
import android.widget.FrameLayout
import com.roy.android.ripple.utils.dp

internal class VideoCircle(context: Context, attrs: AttributeSet?, style: Int, res: Int) : FrameLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    this.style = Paint.Style.STROKE
    this.strokeWidth = context.dp(3).toFloat()
    this.strokeCap = Paint.Cap.ROUND
  }
  var progress = 0f
    set(value) {
      field = value.coerceIn(0f, 1f)
      invalidate()
    }

  init {
    background = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(Color.BLACK)
    }
    clipToOutline = true
  }

  override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
    val side = minOf(MeasureSpec.getSize(widthMeasureSpec), MeasureSpec.getSize(heightMeasureSpec))
    val square = MeasureSpec.makeMeasureSpec(side, MeasureSpec.EXACTLY)
    super.onMeasure(square, square)
  }

  override fun dispatchDraw(canvas: Canvas) {
    super.dispatchDraw(canvas)
    val pad = stroke.strokeWidth * 0.6f
    stroke.color = 0x66FFFFFF
    canvas.drawArc(pad, pad, width - pad, height - pad, -90f, 360f, false, stroke)
    if (0f < progress) {
      stroke.color = Color.WHITE
      canvas.drawArc(pad, pad, width - pad, height - pad, -90f, 360f * progress, false, stroke)
    }
  }
}
