package com.roy.android.ripple.modules.scan

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.EncodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import java.nio.ByteBuffer
import java.security.MessageDigest

internal data class RippleCode(val kind: Kind, val id: Int) {
  enum class Kind(val path: String) {
    USER("user"), GROUP("group")
  }

  init {
    require(0 < id)
  }

  fun encode(address: String) = "${prefix(address)}${kind.path}/$id"

  fun matrix(address: String) = QRCodeWriter().encode(
    encode(address), BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M)
  )

  companion object {
    // A namespace prevents accidental matches between servers. It grants no access.
    private fun prefix(address: String): String {
      require(address.isNotBlank())
      val digest = MessageDigest.getInstance("SHA-256").digest(address.encodeToByteArray())
      val server = digest.take(10).joinToString("") { (it.toInt() and 255).toString(16).padStart(2, '0') }
      return "ripple://v1/$server/"
    }

    fun parse(value: String, address: String): RippleCode? {
      if (80 < value.length || address.isBlank()) {
        return null
      }
      val prefix = prefix(address)
      if (!value.startsWith(prefix)) {
        return null
      }
      val path = value.substring(prefix.length)
      val kind = Kind.entries.firstOrNull { it.path == path.substringBefore('/') } ?: return null
      val id = path.substringAfter('/').toIntOrNull() ?: return null
      return if (0 < id && path == "${kind.path}/$id") { RippleCode(kind, id) } else { null }
    }
  }
}

// CameraX can pad each luminance row. Only copy visible pixels, never chroma or row padding.
internal class QRDecoder {
  private var pixels = ByteArray(0)
  private val reader = QRCodeReader()

  fun read(buffer: ByteBuffer, width: Int, height: Int, stride: Int): String? {
    if (0 >= width || 0 >= height || width > stride || buffer.remaining() < (height - 1L) * stride + width) {
      return null
    }
    val source = buffer.duplicate()
    val start = source.position()
    if (pixels.size < width * height) {
      pixels = ByteArray(width * height)
    }
    for (row in 0 until height) {
      source.position(start + row * stride)
      source.get(pixels, row * width, width)
    }
    val plane = PlanarYUVLuminanceSource(pixels, width, height, 0, 0, width, height, false)
    return try {
      reader.decode(BinaryBitmap(HybridBinarizer(plane))).text
    } catch (x: Throwable) {
      if (x !is ReaderException) {
        throw x
      }
      null
    } finally {
      reader.reset()
    }
  }
}
