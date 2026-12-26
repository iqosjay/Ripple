package com.roy.android.ripple.modules.chat.message

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import com.roy.android.ripple.modules.media.recordingSeconds

class VoiceSlotTest {
  @Test
  fun playingUsesTheWaveformSlotAndDoesNotMoveTheReceipt() {
    val incoming = voiceSlot(300, 66, 0, 6, 48, 108)
    val outgoing = voiceSlot(300, 66, 18, 6, 48, 108)
    assertEquals(VoiceSlot(66, 108, 180), incoming)
    assertEquals(VoiceSlot(66, 108, 204), outgoing)
    assertEquals(incoming.width, outgoing.width - 18 - 6)
  }

  @Test
  fun largeTextAndNarrowRoomsShareWidthWithoutAddingAnotherLine() {
    for (available in 1..600) {
      val slot = voiceSlot(available, 160, 18, 6, 48, 108)
      assertTrue(slot.width <= available)
      assertTrue(slot.label in 0..160)
      assertTrue(slot.track in 0..108)
      if (126 <= available) {
        assertTrue(48 <= slot.label)
        assertTrue(48 <= slot.track)
        assertEquals(slot.width, slot.label + slot.track + 30)
      }
    }
  }

  @Test
  fun voiceDurationUsesWholeSecondsEvenForShortRecordings() {
    assertEquals(1L, recordingSeconds(120))
    assertEquals(3L, recordingSeconds(3000))
    assertEquals(61L, recordingSeconds(60001))
  }
}
