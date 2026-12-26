package com.roy.android.ripple.modules.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CallIceTest {
  private val local = "candidate:3 1 udp 2122194687 192.0.2.5 21730 typ host generation 0"
  private val masked = "candidate:23 1 tcp 1518280447 camera.local 9 typ host tcptype active"
  private val relay = "candidate:7 1 UDP 2122194687 192.0.2.22 23110 typ relay"

  @Test
  fun nativeAndBrowserHostCandidatesPassWithoutAcceptingRelayOrLineBreaks() {
    assertTrue(CallIce.accepts(local))
    assertTrue(CallIce.accepts(masked))
    assertFalse(CallIce.accepts(relay))
    assertFalse(CallIce.accepts("$relay typ host"))
    assertFalse(CallIce.accepts("$local\r\na=$relay"))
  }

  @Test
  fun embeddedCandidatesFollowTheSameRuleAndPreserveTheFinalSdpTerminator() {
    val input = "v=0\r\na=$local\r\na=$relay\r\na=$masked\r\na=end-of-candidates\r\n"
    assertEquals("v=0\r\na=$local\r\na=$masked\r\na=end-of-candidates\r\n", CallIce.description(input))
  }
}
