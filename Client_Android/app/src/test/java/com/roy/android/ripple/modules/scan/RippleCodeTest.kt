package com.roy.android.ripple.modules.scan

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.ByteBuffer

class RippleCodeTest {
  private val address = "127.0.0.1:4444"

  @Test
  fun sameNumberRoutesToDistinctTargetsOnTheSameServerOnly() {
    for (kind in listOf(RippleCode.Kind.USER, RippleCode.Kind.GROUP)) {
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
  fun emailCodesRequireAValidCanonicalAddressAndMatchingServer() {
    val library = System.getenv("RIPPLE_TEST_SQLITE_LIBRARY")
    org.junit.Assume.assumeTrue(!library.isNullOrBlank())
    System.load(requireNotNull(library))
    val email = "a+100%tag@example.test"
    val code = RippleCode(RippleCode.Kind.EMAIL, 0, email)
    val encoded = code.encode(address)
    assertEquals("a%2B100%25tag%40example.test", encoded.substringAfterLast('/'))
    assertEquals(code, RippleCode.parse(encoded, address))
    assertNull(RippleCode.parse(encoded, "127.0.0.1:4445"))
    for (invalid in listOf(email, "a%40site", "a%4", "a%40test.test?x", "a%2Fb%40example.test", "%00%40example.test", "123")) {
      assertNull(RippleCode.parse(encoded.substringBeforeLast('/') + "/" + invalid, address))
    }
    val longest = "%".repeat(64) + "@" + "a".repeat(63) + "." + "b".repeat(63) + "." + "c".repeat(61)
    val large = RippleCode(RippleCode.Kind.EMAIL, 0, longest)
    assertEquals(large, RippleCode.parse(large.encode(address), address))
    assertDecodes(large)
  }

  @Test
  fun realMatrixDecodesWithCameraStrideOffsetAndRotation() {
    for (kind in listOf(RippleCode.Kind.USER, RippleCode.Kind.GROUP)) {
      assertDecodes(RippleCode(kind, Int.MAX_VALUE))
    }
  }

  private fun assertDecodes(code: RippleCode) {
    val reader = QRDecoder()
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
