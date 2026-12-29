package com.roy.android.ripple.modules.media

import org.junit.Assert.assertEquals
import org.junit.Test

class VideoSizeTest {
  @Test
  fun portraitAndLandscapeKeepTheirAspectFromCoverToPlayer() {
    assertEquals(VideoSize(360, 640), videoSize(720, 1280, 640, 640, upscale = false))
    assertEquals(VideoSize(640, 360), videoSize(1280, 720, 640, 640, upscale = false))
    assertEquals(VideoSize(146, 260), videoSize(360, 640, 260, 260))
    assertEquals(VideoSize(1080, 1920), videoSize(720, 1280, 1080, 2376))
    assertEquals(VideoSize(1080, 608), videoSize(1280, 720, 1080, 2376))
  }

  @Test
  fun squareSmallAndNarrowSourcesRemainValid() {
    assertEquals(VideoSize(260, 260), videoSize(512, 512, 260, 260))
    assertEquals(VideoSize(160, 90), videoSize(160, 90, 640, 640, upscale = false))
    assertEquals(VideoSize(1, 260), videoSize(1, 4096, 260, 260))
  }
}
