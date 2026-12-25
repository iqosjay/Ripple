package com.roy.android.ripple.modules.scan

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.ByteBuffer

class RippleCodeTest {
  private val address = "127.0.0.1:4444"

  @Test
  fun sameNumberRoutesToDistinctTargetsOnTheSameServerOnly() {
    for (kind in RippleCode.Kind.entries) {
      val code = RippleCode(kind, 10001)
      val encoded = code.encode(address)
      assertEquals(code, RippleCode.parse(encoded, address))
      assertNull(RippleCode.parse(encoded, "127.0.0.1:4445"))
      assertNull(RippleCode.parse(encoded, ""))
      for (value in listOf("0", "-1", "001", "+1", "123 ", "123?x", "123#x", "１２", "2147483648", "1/2", "")) {
        assertNull(RippleCode.parse(encoded.replace("10001", value), address))
      }
      assertNull(RippleCode.parse(encoded.replace("v1/", "v2/"), address))
      assertNull(RippleCode.parse("https://example.test", address))
    }
  }

  @Test
  fun realMatrixDecodesWithCameraStrideOffsetAndRotation() {
    val reader = QRDecoder()
    for (kind in RippleCode.Kind.entries) {
      val code = RippleCode(kind, Int.MAX_VALUE)
      val matrix = code.matrix(address)
      val size = matrix.width * 8
      val stride = size + 15
      val buffer = ByteBuffer.allocate(9 + stride * size)
      buffer.position(9)
      for (row in 0 until size) {
        for (col in 0 until size) {
          val dark = matrix.get(row / 8, matrix.width - 1 - col / 8)
          buffer.put(9 + row * stride + col, if (dark) { 0 } else { -1 })
        }
      }
      assertEquals(code.encode(address), reader.read(buffer, size, size, stride))
      assertEquals(9, buffer.position())
      assertNull(reader.read(buffer, size, size, size - 1))
      assertNull(reader.read(ByteBuffer.allocate(10), size, size, stride))
      assertNull(reader.read(ByteBuffer.allocate(size * size), size, size, size))
    }
  }
}
