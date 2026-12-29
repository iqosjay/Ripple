package com.roy.android.ripple.modules.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeGestureTest {
  @Test
  fun buttonFollowsTheFingerEvenOnAShortList() {
    val drag = FloatingButtonDrag(8)
    drag.begin()
    assertEquals(null, drag.move(1f, -7f))
    assertEquals(false, drag.move(3f, -10f))
    assertEquals(null, drag.move(4f, -110f))
    assertEquals(null, drag.move(5f, -102f))
    assertEquals(true, drag.move(6f, -99f))
    assertEquals(null, drag.move(6f, 55f))
    assertEquals(false, drag.move(7f, 45f))
    drag.begin()
    assertEquals(true, drag.move(-3f, 11f))
  }

  @Test
  fun horizontalAndCancelledGesturesNeverToggleTheButton() {
    val drag = FloatingButtonDrag(8)
    for (dx in listOf(-33f, 33f, 12f)) {
      drag.begin()
      assertEquals(null, drag.move(dx, -10f))
      assertEquals(null, drag.move(dx, 90f))
    }
    drag.begin()
    drag.cancel()
    assertEquals(null, drag.move(0f, 100f))
  }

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
  fun thresholdFeedbackIgnoresJitterAndOnlyRepeatsAfterPullingBack() {
    val pull = ArchivePull(8, 1f)
    assertFalse(pull.drag(117f))
    assertTrue(pull.drag(118f))
    assertFalse(pull.drag(117f))
    assertFalse(pull.drag(110f))
    assertTrue(pull.ready)
    assertTrue(pull.drag(109f))
    assertFalse(pull.ready)
    assertFalse(pull.drag(117f))
    assertTrue(pull.drag(118f))
    assertFalse(pull.drag(160f))
    assertFalse(pull.release(false))
    assertFalse(pull.ready)
    assertFalse(pull.drag(117f))
    assertFalse(pull.release(true))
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
