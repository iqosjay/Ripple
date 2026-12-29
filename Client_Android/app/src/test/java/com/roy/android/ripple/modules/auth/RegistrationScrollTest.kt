package com.roy.android.ripple.modules.auth

import org.junit.Assert.assertEquals
import org.junit.Test

class RegistrationScrollTest {
  @Test
  fun leavesTwentyFourDpBelowThePaintedCellsAfterTheImeResizesTheWindow() {
    val bottom = 1280
    val viewport = 1060
    val gap = 24 * 3
    val y = registrationScrollY(1140, bottom, viewport, gap)
    assertEquals(gap, viewport - (bottom - y))
  }

  @Test
  fun changesInKeyboardHeightDoNotAccumulateOffsets() {
    for (viewport in listOf(390, 210, 356, 390)) {
      val y = registrationScrollY(384, 430, viewport, 24)
      assertEquals(24, viewport - (430 - y))
    }
  }

  @Test
  fun shortLandscapeWindowsPreserveTheTopEdge() {
    assertEquals(352, registrationScrollY(352, 402, 63, 24))
    assertEquals(352, registrationScrollY(352, 402, 50, 24))
  }

  @Test
  fun tallWindowsDoNotScrollPastTheStartOfTheForm() {
    assertEquals(0, registrationScrollY(352, 402, 510, 24))
    assertEquals(0, registrationScrollY(352, 402, 426, 24))
  }
}
