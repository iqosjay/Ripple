package com.roy.android.ripple.modules.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeGestureTest {
  @Test
  fun ignoresSmallMotionAndSeparatesEveryDirection() {
    assertEquals(HomeGesture.WAIT, HomeGesture.resolve(8f, 6f, 8))
    assertEquals(HomeGesture.DRAWER, HomeGesture.resolve(25f, 8f, 8))
    assertEquals(HomeGesture.SWIPE, HomeGesture.resolve(-25f, 8f, 8))
    assertEquals(HomeGesture.PULL, HomeGesture.resolve(9f, 17f, 8))
    assertEquals(HomeGesture.SCROLL, HomeGesture.resolve(10f, -17f, 8))
    assertEquals(HomeGesture.SCROLL, HomeGesture.resolve(11f, 10f, 8))
  }

  @Test
  fun aShortPullReturnsWithoutOpening() {
    val pull = ArchivePull(8, 1f)
    pull.drag(8f)
    assertEquals(0f, pull.offset, 0f)
    pull.drag(117f)
    assertFalse(pull.ready)
    assertFalse(pull.release(true))
    assertEquals(0f, pull.offset, 0f)
  }

  @Test
  fun aPullCanDisarmAndRearmBeforeRelease() {
    val pull = ArchivePull(8, 1f)
    pull.drag(118f)
    assertTrue(pull.ready)
    pull.drag(91f)
    assertFalse(pull.ready)
    assertFalse(pull.release(true))
    pull.drag(145f)
    pull.drag(50f)
    pull.drag(135f)
    assertTrue(pull.release(true))
    assertFalse(pull.ready)
  }

  @Test
  fun cancellationAndDensityAreRespected() {
    val pull = ArchivePull(24, 3f)
    pull.drag(120f)
    assertFalse(pull.ready)
    pull.drag(1500f)
    assertEquals(216f, pull.offset, 0f)
    assertEquals(1f, pull.progress, 0f)
    assertFalse(pull.release(false))
    assertEquals(0f, pull.progress, 0f)
  }
}
