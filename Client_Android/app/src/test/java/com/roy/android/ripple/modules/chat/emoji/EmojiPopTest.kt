package com.roy.android.ripple.modules.chat.emoji

import com.roy.android.ripple.utils.PopMotion
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class EmojiPopTest {
  @Test
  fun scalesFromZeroThroughTheRequestedPeakThenSettles() {
    assertEquals(0f, PopMotion.scale(0L, 0), 0f)
    assertEquals(1.2f, PopMotion.scale(PopMotion.RISE_MS, 0), 0.0001f)
    assertEquals(1f, PopMotion.scale(PopMotion.DURATION_MS, 0), 0f)
    assertEquals(1f, PopMotion.scale(2000L, 0), 0f)
  }

  @Test
  fun startsEachCellAfterItsPredecessorAcrossRowBoundaries() {
    for (index in 1..48) {
      val start = index * PopMotion.STEP_MS
      assertEquals(0f, PopMotion.scale(start, index), 0f)
      assertTrue(0f < PopMotion.scale(start, index - 1))
      assertEquals(1.2f, PopMotion.scale(start + PopMotion.RISE_MS, index), 0.0001f)
      assertEquals(1f, PopMotion.scale(start + PopMotion.DURATION_MS, index), 0f)
    }
  }
}
