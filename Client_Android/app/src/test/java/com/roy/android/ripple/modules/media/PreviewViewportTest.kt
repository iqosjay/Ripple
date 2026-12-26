package com.roy.android.ripple.modules.media

import org.junit.Assert.assertEquals
import org.junit.Test

class PreviewViewportTest {
  private val viewport = PreviewViewport()

  @Test
  fun wideAndTallPhotosFitWithoutCropping() {
    viewport.fit(400, 800, 1600, 900)
    assertFrame(200f, 400f, 400f, 225f)
    viewport.fit(800, 400, 900, 1600)
    assertFrame(400f, 200f, 225f, 400f)
  }

  @Test
  fun pinchKeepsTheImagePointUnderTheFingers() {
    viewport.fit(400, 400, 600, 600)
    viewport.scale(2f, 100f, 300f)
    assertFrame(300f, 100f, 800f, 800f)
    viewport.scale(.5f, 100f, 300f)
    assertFrame(200f, 200f, 400f, 400f)
  }

  @Test
  fun draggingStopsAtTheImageEdgeAndRecentersTheShortAxis() {
    viewport.fit(400, 800, 1600, 900)
    viewport.scale(2f, 200f, 400f)
    viewport.move(-900f, 900f)
    assertFrame(0f, 400f, 800f, 450f)
    viewport.move(900f, -900f)
    assertFrame(400f, 400f, 800f, 450f)
  }

  @Test
  fun replacingTheThumbnailPreservesZoomButANewPhotoStartsFitted() {
    viewport.fit(360, 640, 320, 320)
    viewport.scale(8f, 180f, 320f)
    viewport.move(12f, 24f)
    viewport.fit(360, 640, 1280, 1280)
    assertFrame(192f, 344f, 1440f, 1440f)
    viewport.reset()
    viewport.fit(360, 640, 1280, 720)
    assertFrame(180f, 320f, 360f, 202.5f)
  }

  private fun assertFrame(x: Float, y: Float, width: Float, height: Float) {
    assertEquals(x, viewport.centerX, .001f)
    assertEquals(y, viewport.centerY, .001f)
    assertEquals(width, viewport.imageWidth, .001f)
    assertEquals(height, viewport.imageHeight, .001f)
  }
}
