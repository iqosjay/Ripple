package com.roy.android.ripple.modules.profile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import com.roy.android.ripple.modules.media.ChatAttachment
import kotlin.math.roundToInt

internal class AvatarPhoto(private val bytes: ByteArray) {
  private val transform = ChatAttachment.orientation(bytes)
  val image: Bitmap = upright(ChatAttachment.decode(bytes, 2048))
  val crop: CropWindow
  private val inverse = Matrix()

  init {
    val bounds = BitmapFactory.Options().apply { this.inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    val rect = RectF(0f, 0f, bounds.outWidth.toFloat(), bounds.outHeight.toFloat())
    transform.mapRect(rect)
    crop = CropWindow(rect.width().roundToInt(), rect.height().roundToInt())
    check(Matrix(transform).apply { this.postTranslate(-rect.left, -rect.top) }.invert(inverse))
  }

  private fun upright(source: Bitmap) = Bitmap.createBitmap(source, 0, 0, source.width, source.height, transform, true)

  // Decode the original region so a tall image is not cropped from a tiny preview.
  @Suppress("DEPRECATION")
  fun export(square: CropWindow.Square, limit: Int): ChatAttachment {
    val (left, top, size) = square
    val area = RectF(left.toFloat(), top.toFloat(), (left + size).toFloat(), (top + size).toFloat())
    inverse.mapRect(area)
    val region = Rect().also { area.round(it) }
    val bitmap = try {
      val decoder = requireNotNull(BitmapRegionDecoder.newInstance(bytes, 0, bytes.size, false))
      try {
        val options = BitmapFactory.Options().apply {
          this.inSampleSize = 1
          while (1024 <= size / this.inSampleSize) {
            this.inSampleSize *= 2
          }
        }
        decoder.decodeRegion(region, options)?.let(::upright)
      } finally {
        decoder.recycle()
      }
    } catch (x: java.io.IOException) {
      null
    }
    val output = Bitmap.createBitmap(512, 512, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(output)
    canvas.drawColor(Color.WHITE)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    if (null != bitmap) {
      canvas.drawBitmap(bitmap, null, Rect(0, 0, 512, 512), paint)
    } else {
      // A few platform decoders only support full-frame images.
      val scale = 512f / size
      canvas.drawBitmap(image, null, RectF(-left * scale, -top * scale, (crop.width - left) * scale, (crop.height - top) * scale), paint)
    }
    return ChatAttachment.jpeg(output, limit)
  }
}
