package com.roy.android.ripple.modules.debug

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DebugTapCounterTest {
  private val counter = DebugTapCounter()

  @Test
  fun sixthTapAtWindowBoundaryTriggersOnce() {
    for (index in 0..4) {
      assertFalse(counter.tap(index * 400L))
    }
    assertTrue(counter.tap(2_000L))
    assertFalse(counter.tap(2_001L))
  }

  @Test
  fun slowTapsCannotExtendTheWindow() {
    // Every pair is close together, but the sixth tap is too late for the first window.
    for (index in 0..4) {
      assertFalse(counter.tap(10_000L + index * 400L))
    }
    assertFalse(counter.tap(12_001L))
    for (index in 1..4) {
      assertFalse(counter.tap(12_001L + index * 100L))
    }
    assertTrue(counter.tap(12_501L))
  }

  @Test
  fun leavingTheActivityClearsPartialGestures() {
    repeat(5) { assertFalse(counter.tap(20_000L + it * 100L)) }
    counter.reset()
    repeat(5) { assertFalse(counter.tap(20_500L + it * 100L)) }
    assertTrue(counter.tap(21_000L))
  }

  @Test
  fun tapsOnDifferentEntriesCannotCombine() {
    val other = DebugTapCounter()
    repeat(3) { assertFalse(counter.tap(30_000L + it * 100L)) }
    repeat(3) { assertFalse(other.tap(30_300L + it * 100L)) }
  }
}
