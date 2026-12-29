package com.roy.android.ripple.widgets

import com.roy.android.ripple.utils.PopMotion
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SelectionPopTest {
  @Test
  fun toolsAndTrailingDeleteStartFromThePhysicalLeftInBothLayouts() {
    for (rtl in listOf(false, true)) {
      val order = if (rtl) { listOf(3, 2, 1, 0) } else { listOf(0, 1, 2, 3) }
      for ((position, index) in order.withIndex()) {
        val start = 30L * position
        fun scale(elapsed: Long) = ActionbarContent.selectionScale(elapsed, index, order.size, rtl)
        assertEquals(0f, scale(start), 0f)
        assertTrue(0f < scale(start + 1))
        assertEquals(1.2f, scale(start + 96), .0001f)
        assertEquals(1f, scale(start + 160), 0f)
      }
    }
  }

  @Test
  fun endingTheClockSettlesAllActionsAndEmojiKeepsItsOwnCadence() {
    val end = PopMotion.duration(4, ActionbarContent.SELECTION_STEP_MS)
    assertEquals(250L, end)
    for (index in 0..3) {
      assertEquals(1f, ActionbarContent.selectionScale(end, index, 4, false), 0f)
    }
    assertEquals(10L, PopMotion.STEP_MS)
    assertEquals(190L, PopMotion.duration(4))
  }
}
