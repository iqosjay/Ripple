package com.roy.android.ripple.modules.debug

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DebugTapCounterTest {
  private val counter = DebugTapCounter()

  @Test
  fun fifthTapAtWindowBoundaryTriggersOnce() {
    repeat(4) { assertFalse(counter.tap(it * 300L)) }
    assertTrue(counter.tap(1_200L))
    repeat(4) { assertFalse(counter.tap(1_201L + it * 100L)) }
    assertTrue(counter.tap(1_601L))
  }

  @Test
  fun oneMillisecondLateKeepsTheFourRecentTaps() {
    repeat(4) { assertFalse(counter.tap(10_000L + it * 300L)) }
    assertFalse(counter.tap(11_201L))
    assertTrue(counter.tap(11_500L))
  }

  @Test
  fun slowTapsCannotExtendTheWindow() {
    repeat(12) { assertFalse(counter.tap(it * 301L)) }
  }

  @Test
  fun longPauseExpiresAllPreviousTaps() {
    repeat(4) { assertFalse(counter.tap(it * 100L)) }
    repeat(4) { assertFalse(counter.tap(1_501L + it * 100L)) }
    assertTrue(counter.tap(1_901L))
  }

  @Test
  fun rollbackRelativeToTheLatestTapStartsANewGesture() {
    repeat(4) { assertFalse(counter.tap(100L + it * 300L)) }
    repeat(4) { assertFalse(counter.tap(800L + it * 100L)) }
    assertTrue(counter.tap(1_200L))
  }

  @Test
  fun leavingTheActivityClearsPartialGestures() {
    repeat(4) { assertFalse(counter.tap(20_000L + it * 100L)) }
    counter.reset()
    repeat(4) { assertFalse(counter.tap(20_500L + it * 100L)) }
    assertTrue(counter.tap(20_900L))
  }

  @Test
  fun tapsOnDifferentEntriesCannotCombine() {
    val other = DebugTapCounter()
    repeat(3) { assertFalse(counter.tap(30_000L + it * 100L)) }
    repeat(3) { assertFalse(other.tap(30_300L + it * 100L)) }
    assertFalse(counter.tap(30_600L))
    assertTrue(counter.tap(30_700L))
    assertFalse(other.tap(30_800L))
    assertTrue(other.tap(30_900L))
  }
}
