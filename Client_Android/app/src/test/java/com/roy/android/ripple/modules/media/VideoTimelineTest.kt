package com.roy.android.ripple.modules.media

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VideoTimelineTest {
  private val timeline = VideoTimeline(10_000)

  @Test
  fun seekingResumesOnlyIfAlreadyPlaying() {
    timeline.run {
      startDrag()
      assertFalse(shouldPlay)
      assertEquals(4500, seek(4500))
      assertFalse(shouldPlay)
      assertNull(seekComplete())
      assertTrue(shouldPlay)
      toggle()
      startDrag()
      assertEquals(10_000, seek(12_000))
      seekComplete()
      assertFalse(shouldPlay)
      assertFalse(playing)
    }
  }

  @Test
  fun repeatedSeeksWaitForTheLastTargetBeforeResuming() {
    timeline.run {
      assertEquals(800, seek(800))
      assertNull(seek(1700))
      assertNull(seek(2400))
      assertEquals(2400, seekComplete())
      assertFalse(shouldPlay)
      assertNull(seek(2400))
      assertNull(seekComplete())
      assertTrue(shouldPlay)
    }
  }

  @Test
  fun focusLossAndANewDragTakePrecedenceOverLateDecoderCallbacks() {
    timeline.run {
      seek(200)
      startDrag()
      complete()
      seekComplete()
      assertFalse(finished)
      assertFalse(shouldPlay)
      assertEquals(0, seek(-5))
      pause()
      seekComplete()
      assertFalse(shouldPlay)
    }
  }

  @Test
  fun completionWaitsForReplayOrAnExplicitSeek() {
    timeline.run {
      complete()
      assertTrue(finished)
      assertFalse(shouldPlay)
      assertEquals(0, toggle())
      assertFalse(finished)
      assertFalse(shouldPlay)
      seekComplete()
      assertTrue(shouldPlay)
      complete()
      seek(2000)
      seekComplete()
      assertNull(toggle())
      assertTrue(shouldPlay)
    }
  }
}
