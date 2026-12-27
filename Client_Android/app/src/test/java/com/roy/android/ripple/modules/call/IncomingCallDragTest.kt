package com.roy.android.ripple.modules.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class IncomingCallDragTest {
  private val drag = IncomingCallDrag(56f)

  @Test
  fun tapsShortSlidesAndDownwardMotionDoNotConfirm() {
    for (y in listOf(100f, 45f, 200f)) {
      drag.begin(20f, 100f)
      assertFalse(drag.release(20f, y))
      assertEquals(0f, drag.progress, 0f)
    }
  }

  @Test
  fun crossingTheThresholdCanBeUndoneBeforeRelease() {
    drag.begin(20f, 100f)
    drag.move(20f, 72f)
    assertEquals(.5f, drag.progress, 0f)
    drag.move(20f, 20f)
    assertTrue(drag.ready)
    assertFalse(drag.release(20f, 60f))
  }

  @Test
  fun theLastSampleCanConfirmExactlyOnce() {
    drag.begin(20f, 100f)
    assertTrue(drag.release(32f, 44f))
    assertFalse(drag.release(32f, 44f))
    assertFalse(drag.tracking)
  }

  @Test
  fun leavingTheLaneOrCancellingRequiresANewGesture() {
    drag.begin(20f, 100f)
    drag.move(90f, 20f)
    assertFalse(drag.release(20f, 20f))
    drag.begin(20f, 100f)
    drag.move(20f, 10f)
    drag.cancel()
    assertFalse(drag.release(20f, 20f))
    drag.begin(20f, 100f)
    assertTrue(drag.release(20f, 0f))
  }
}
