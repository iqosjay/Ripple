package com.roy.android.ripple.modules.chat.message

import org.junit.Assert.assertEquals
import org.junit.Test

class SendingClockTest {
  @Test
  fun theHourHandMovesContinuouslyByThirtyDegreesPerTurn() {
    for (turn in 0..10) {
      val start = minuteDegrees(turn * MINUTE_TURN_MS)
      val half = minuteDegrees(turn * MINUTE_TURN_MS + MINUTE_TURN_MS / 2)
      val end = minuteDegrees((turn + 1) * MINUTE_TURN_MS)
      assertEquals(360f, end - start, 0f)
      assertEquals(15f, hourDegrees(half) - hourDegrees(start), 0f)
      assertEquals(30f, hourDegrees(end) - hourDegrees(start), 0f)
    }
  }

  @Test
  fun bothHandsWrapTogetherWithoutAccumulatingFrameRoundingErrors() {
    val cycle = 12 * MINUTE_TURN_MS
    assertEquals(0f, minuteDegrees(cycle), 0f)
    val initial = minuteDegrees(333L)
    val later = minuteDegrees(100_000L * cycle + 333L)
    assertEquals(initial, later, 0f)
    assertEquals(hourDegrees(initial), hourDegrees(later), 0f)
    assertEquals(120f, hourDegrees(minuteDegrees(cycle - 1)) % 360f, .02f)
  }
}
