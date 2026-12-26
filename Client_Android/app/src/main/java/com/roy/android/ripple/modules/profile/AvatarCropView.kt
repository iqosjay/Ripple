package com.roy.android.ripple.modules.profile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.util.AttributeSet
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import com.roy.android.ripple.utils.dpf

internal class AvatarCropView(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
  private val mask = Path()
  private val rect = RectF()
  private var diameter = 1f
  private var lastX = 0f
  private var lastY = 0f
  var photo: AvatarPhoto? = null
    set(value) {
      field = value
      invalidate()
    }

  private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
    override fun onScale(detector: ScaleGestureDetector): Boolean {
      photo?.crop?.zoom(detector.scaleFactor, (detector.focusX - width * .5f) / diameter, (detector.focusY - height * .5f) / diameter)
      invalidate()
      return true
    }
  }).apply { this.isQuickScaleEnabled = false }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    diameter = (minOf(w, h) - 40.dpf).coerceAtLeast(1f)
    mask.run {
      reset()
      fillType = Path.FillType.EVEN_ODD
      addRect(0f, 0f, w.toFloat(), h.toFloat(), Path.Direction.CW)
      addCircle(w * .5f, h * .5f, diameter * .5f, Path.Direction.CW)
    }
  }

  override fun onDraw(canvas: Canvas) {
    canvas.drawColor(Color.BLACK)
    val source = photo ?: return
    val crop = source.crop
    val scale = diameter / crop.side
    val left = width * .5f - crop.x * scale
    val top = height * .5f - crop.y * scale
    rect.set(left, top, left + scale * crop.width, top + scale * crop.height)
    paint.style = Paint.Style.FILL
    paint.color = Color.WHITE
    canvas.drawRect(rect, paint)
    canvas.drawBitmap(source.image, null, rect, paint)
    paint.color = 0xA5000000.toInt()
    canvas.drawPath(mask, paint)
    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 2.dpf
    paint.color = Color.WHITE
    canvas.drawCircle(width * .5f, height * .5f, diameter * .5f, paint)
  }

  override fun onTouchEvent(event: MotionEvent): Boolean {
    val crop = photo?.crop ?: return false
    if (!isEnabled) {
      return false
    }
    val action = event.actionMasked
    val skip = if (MotionEvent.ACTION_POINTER_UP == action) { event.actionIndex } else { -1 }
    val count = event.pointerCount - if (0 <= skip) { 1 } else { 0 }
    var x = 0f
    var y = 0f
    for (i in 0 until event.pointerCount) {
      if (skip != i) {
        x += event.getX(i) / count
        y += event.getY(i) / count
      }
    }
    if (MotionEvent.ACTION_MOVE == action) {
      crop.drag((x - lastX) / diameter, (y - lastY) / diameter)
      invalidate()
    }
    lastX = x
    lastY = y
    pinch.onTouchEvent(event)
    if (MotionEvent.ACTION_UP == action) {
      performClick()
    }
    return true
  }

  override fun performClick(): Boolean = super.performClick()
}
