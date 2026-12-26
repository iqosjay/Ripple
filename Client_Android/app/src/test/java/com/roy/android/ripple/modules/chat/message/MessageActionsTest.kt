package com.roy.android.ripple.modules.chat.message

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MessageActionsTest {
  @Test
  fun partialBubblesMustBeReadableEvenForOversizedMessages() {
    assertFalse(readableArea(1, 52, 700))
    assertFalse(readableArea(25, 52, 700))
    assertTrue(readableArea(26, 52, 700))
    assertTrue(readableArea(350, 2000, 700))
    assertFalse(readableArea(0, 52, 0))
  }
}
