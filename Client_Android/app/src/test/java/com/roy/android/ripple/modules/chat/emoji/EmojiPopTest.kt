package com.roy.android.ripple.modules.chat.emoji

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class EmojiPopTest {
  @Test
  fun scalesFromZeroThroughTheRequestedPeakThenSettles() {
    assertEquals(0f, EmojiPop.scale(0L, 0), 0f)
    assertEquals(1.2f, EmojiPop.scale(EmojiPop.RISE_MS, 0), 0.0001f)
    assertEquals(1f, EmojiPop.scale(EmojiPop.DURATION_MS, 0), 0f)
    assertEquals(1f, EmojiPop.scale(2000L, 0), 0f)
  }

  @Test
  fun startsEachCellAfterItsPredecessorAcrossRowBoundaries() {
    for (index in 1..48) {
      val start = index * EmojiPop.STEP_MS
      assertEquals(0f, EmojiPop.scale(start, index), 0f)
      assertTrue(0f < EmojiPop.scale(start, index - 1))
      assertEquals(1.2f, EmojiPop.scale(start + EmojiPop.RISE_MS, index), 0.0001f)
      assertEquals(1f, EmojiPop.scale(start + EmojiPop.DURATION_MS, index), 0f)
    }
  }
}
