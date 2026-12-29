package com.roy.android.ripple.modules.auth

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CodeShakeTest {
  @Test
  fun reversesDirectionAndSettlesAtTheOriginalPosition() {
    assertEquals(0f, codeShakeOffset(0f), 0f)
    assertTrue(0f > codeShakeOffset(.125f))
    assertTrue(0f < codeShakeOffset(.375f))
    assertTrue(codeShakeOffset(.125f) < codeShakeOffset(.625f))
    assertTrue(codeShakeOffset(.375f) > codeShakeOffset(.875f))
    assertEquals(0f, codeShakeOffset(1f), 0f)
  }
}
