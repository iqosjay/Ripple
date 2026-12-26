package com.roy.android.ripple.modules.chat.composer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ComposerHeightTest {
  @Test
  fun firstPanelUsesFallbackUntilAnImeIsMeasured() {
    val heights = ComposerHeight(320)
    assertEquals(0, heights.reserved)
    heights.showPanel()
    heights.report(0)
    assertEquals(320, heights.reserved)
    heights.requestKeyboard()
    assertTrue(heights.waiting)
    heights.report(0)
    assertEquals(320, heights.reserved)
    heights.report(416)
    assertFalse(heights.waiting)
    assertEquals(416, heights.reserved)
    assertEquals(416, heights.preferred)
  }

  @Test
  fun switchingBetweenPanelAndImeNeverStacksOrCollapsesTheSpace() {
    val heights = ComposerHeight(320)
    heights.report(404)
    heights.showPanel()
    for (value in listOf(404, 276, 128, 0)) {
      heights.report(value)
      assertEquals(404, heights.reserved)
    }
    heights.requestKeyboard()
    heights.report(0)
    assertEquals(404, heights.reserved)
    heights.report(404)
    assertEquals(404, heights.reserved)
    heights.report(0)
    assertEquals(0, heights.reserved)
    heights.showPanel()
    assertEquals(404, heights.reserved)
  }

  @Test
  fun rapidRetoggleAndReopeningKeepTheLastUsableMeasurement() {
    val heights = ComposerHeight(275)
    heights.report(460)
    heights.showPanel()
    heights.requestKeyboard()
    heights.showPanel()
    heights.report(0)
    assertFalse(heights.waiting)
    assertEquals(460, heights.reserved)
    heights.reset()
    assertEquals(0, heights.reserved)
    assertFalse(heights.panel)
    heights.showPanel()
    assertEquals(460, heights.reserved)
  }
}
