// Adapted from iqosjay/MFA (8e48c547), scanner/QRCodeImageDecoder.kt.
package com.roy.android.ripple.modules.scan

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import androidx.core.graphics.ColorUtils
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.NotFoundException
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.multi.qrcode.QRCodeMultiReader
import java.io.IOException

internal object QRCodeImageDecoder {
  private const val MAX_IMAGE_SIDE = 2560
  private const val MAX_IMAGE_PIXELS = 4_194_304L
  private val detectionHints = mapOf(DecodeHintType.TRY_HARDER to true)
  private val pureQRHints = mapOf(DecodeHintType.PURE_BARCODE to true)

  fun decode(contentResolver: ContentResolver, uri: Uri): List<String> {
    val source = readSource(contentResolver, uri)
    return decodeSource(source).ifEmpty { decodeSource(source.invert()) }
  }

  private fun readSource(contentResolver: ContentResolver, uri: Uri): LuminanceSource {
    val bounds = BitmapFactory.Options().apply {
      this.inJustDecodeBounds = true
    }
    readBitmap(contentResolver, uri, bounds)
    if (0 >= bounds.outWidth || 0 >= bounds.outHeight) {
      throw IOException("Cannot determine image dimensions")
    }

    val options = BitmapFactory.Options().apply {
      this.inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight)
      this.inPreferredConfig = Bitmap.Config.ARGB_8888
    }
    val bitmap = readBitmap(contentResolver, uri, options) ?: throw IOException("Cannot decode image")
    val width = bitmap.width
    val height = bitmap.height
    val pixels = try {
      if (MAX_IMAGE_SIDE < maxOf(width, height) || MAX_IMAGE_PIXELS < width.toLong() * height) {
        throw IOException("Image dimensions changed")
      }
      IntArray(width * height).also { pixels ->
        bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
        if (bitmap.hasAlpha()) {
          // ZXing ignores alpha, so transparent backgrounds need a light quiet zone.
          for (index in pixels.indices) {
            if (255 != Color.alpha(pixels[index])) {
              pixels[index] = ColorUtils.compositeColors(pixels[index], Color.WHITE)
            }
          }
        }
      }
    } finally {
      bitmap.recycle()
    }
    return RGBLuminanceSource(width, height, pixels)
  }

  private fun readBitmap(contentResolver: ContentResolver, uri: Uri, options: BitmapFactory.Options): Bitmap? {
    val stream = contentResolver.openInputStream(uri) ?: throw IOException("Cannot open image")
    return stream.use { BitmapFactory.decodeStream(it, null, options) }
  }

  private fun sampleSize(width: Int, height: Int): Int {
    var sample = 1
    while (true) {
      val sampledWidth = (width - 1) / sample + 1
      val sampledHeight = (height - 1) / sample + 1
      if (MAX_IMAGE_SIDE >= maxOf(sampledWidth, sampledHeight) && MAX_IMAGE_PIXELS >= sampledWidth.toLong() * sampledHeight) {
        return sample
      }
      sample *= 2
    }
  }

  private fun decodeSource(source: LuminanceSource): List<String> {
    val image = BinaryBitmap(HybridBinarizer(source))
    val reader = QRCodeMultiReader()
    try {
      val results = reader.decodeMultiple(image, detectionHints)
      if (results.isNotEmpty()) {
        return results.map { it.text }.distinct()
      }
    } catch (x: Throwable) {
      if (x !is NotFoundException) {
        throw x
      }
    }

    for (hints in listOf(detectionHints, pureQRHints)) {
      try {
        return listOf(reader.decode(image, hints).text)
      } catch (x: Throwable) {
        if (x !is ReaderException) {
          throw x
        }
      }
    }
    return emptyList()
  }
}
