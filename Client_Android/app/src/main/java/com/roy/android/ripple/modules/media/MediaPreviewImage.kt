package com.roy.android.ripple.modules.media

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.BitmapDrawable
import android.util.AttributeSet
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.widget.ImageView
import androidx.core.graphics.withClip
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

internal class MediaPreviewImage(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val viewport = PreviewViewport()
  private val start = RectF()
  private val visible = Rect()
  private val bounds = RectF()
  private val crop = RectF()
  private val mask = Path()
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
  private var image: Bitmap? = null
  private var video = false
  var progress = 0f
    set(value) {
      field = value
      invalidate()
    }

  private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
    override fun onScale(detector: ScaleGestureDetector): Boolean {
      if (1f == progress) {
        viewport.scale(detector.scaleFactor, detector.focusX, detector.focusY)
        invalidate()
      }
      return true
    }
  }).apply { this.isQuickScaleEnabled = false }

  private val gestures = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
    override fun onDown(event: MotionEvent) = true
    override fun onSingleTapUp(event: MotionEvent) = performClick()
    override fun onScroll(first: MotionEvent?, last: MotionEvent, dx: Float, dy: Float): Boolean {
      if (1f == progress && !pinch.isInProgress) {
        viewport.move(-dx, -dy)
        invalidate()
      }
      return true
    }
  })

  override fun onTouchEvent(event: MotionEvent): Boolean {
    if (video) {
      return super.onTouchEvent(event)
    }
    pinch.onTouchEvent(event)
    gestures.onTouchEvent(event)
    return true
  }

  override fun performClick() = super.performClick()

  fun display(bitmap: Bitmap?, circular: Boolean) {
    image = bitmap
    video = circular
    if (null == bitmap) {
      viewport.reset()
    }
    fit()
    invalidate()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    fit()
  }

  private fun fit() {
    val bitmap = image ?: return
    if (!video) {
      viewport.fit(width, height, bitmap.width, bitmap.height)
    }
  }

  // Capture geometry only. A RecyclerView can bind the same ImageView to a new message before return.
  private var thumbRadius = 8.dpf

  fun locate(source: View, draft: Boolean = false): Boolean {
    if (!source.isShown || !isLaidOut || !source.getLocalVisibleRect(visible)) {
      return false
    }
    if (source is ImageView && null == source.drawable) {
      return false
    }
    // A tap can arrive before the adapter finishes decoding the cover.
    if (null == image) {
      val bitmap = ((source as? ImageView)?.drawable as? BitmapDrawable)?.bitmap ?: return false
      display(bitmap, video)
    }
    thumbRadius = when {
      source !is ImageView -> minOf(source.width, source.height) / 2f
      draft                -> 12.dpf
      else                 -> 8.dpf
    }
    val origin = IntArray(2)
    val point = IntArray(2)
    getLocationInWindow(origin)
    source.getLocationInWindow(point)
    val x = (point[0] - origin[0]).toFloat()
    val y = (point[1] - origin[1]).toFloat()
    start.set(x, y, x + source.width, y + source.height)
    return !start.isEmpty
  }

  override fun onDraw(canvas: Canvas) {
    val bitmap = image ?: return
    val side = (minOf(width, height) - 2 * VIDEO_MARGIN_DP.dpi).coerceAtLeast(1).toFloat()
    val targetWidth = if (video) { side } else { viewport.imageWidth }
    val targetHeight = if (video) { side } else { viewport.imageHeight }
    val targetX = if (video) { width / 2f } else { viewport.centerX }
    val targetY = if (video) { height / 2f } else { viewport.centerY }
    val remaining = 1f - progress
    val x = start.centerX() * remaining + targetX * progress
    val y = start.centerY() * remaining + targetY * progress
    val halfWidth = (start.width() * remaining + targetWidth * progress) / 2f
    val halfHeight = (start.height() * remaining + targetHeight * progress) / 2f
    if (0f >= halfWidth || 0f >= halfHeight) {
      return
    }
    bounds.set(x - halfWidth, y - halfHeight, x + halfWidth, y + halfHeight)
    val radius = if (video) { halfWidth } else { thumbRadius * remaining }
    mask.rewind()
    mask.addRoundRect(bounds, radius, radius, Path.Direction.CW)
    // Match the bubble's CENTER_CROP at the start and reveal the full aspect ratio as it opens.
    val scale = maxOf(bounds.width() / bitmap.width, bounds.height() / bitmap.height) / 2f
    val dx = bitmap.width * scale
    val dy = bitmap.height * scale
    crop.set(x - dx, y - dy, x + dx, y + dy)
    canvas.withClip(mask) {
      if (0f < remaining) {
        clipRect(
          bounds.left + visible.left * remaining, bounds.top + visible.top * remaining,
          bounds.right - (start.width() - visible.right) * remaining, bounds.bottom - (start.height() - visible.bottom) * remaining
        )
      }
      drawBitmap(bitmap, null, crop, paint)
    }
  }

  companion object {
    const val VIDEO_MARGIN_DP = 8
  }
}
