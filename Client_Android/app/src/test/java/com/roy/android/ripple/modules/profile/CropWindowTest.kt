package com.roy.android.ripple.modules.profile

import org.junit.Assert.assertEquals
import org.junit.Test

class CropWindowTest {
  @Test
  fun longImagesCanReachBothEdgesAndReset() {
    val tall = CropWindow(800, 32000)
    tall.drag(1f, 80f)
    assertEquals(CropWindow.Square(0, 0, 800), tall.square())
    tall.drag(-1f, -80f)
    assertEquals(CropWindow.Square(0, 31200, 800), tall.square())
    tall.reset()
    assertEquals(CropWindow.Square(0, 15600, 800), tall.square())
    val wide = CropWindow(12000, 800)
    wide.drag(-16f, 0f)
    assertEquals(CropWindow.Square(11200, 0, 800), wide.square())
  }

  @Test
  fun zoomKeepsFocalPointAndNeverExposesAnEmptyEdge() {
    val crop = CropWindow(1200, 800)
    crop.zoom(2f, .25f, -.25f)
    assertEquals(CropWindow.Square(500, 100, 400), crop.square())
    crop.zoom(100f, 0f, 0f)
    crop.drag(-20f, 20f)
    assertEquals(CropWindow.Square(1100, 0, 100), crop.square())
    crop.zoom(.01f, 0f, 0f)
    assertEquals(CropWindow.Square(400, 0, 800), crop.square())
  }
}
