package com.roy.android.ripple.modules.call

import com.roy.android.ripple.core.RippleClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.webrtc.PeerConnection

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
  fun acceptedRelayConfigurationAppliesToEmbeddedAndTrickledCandidates() {
    val reflexive = "candidate:4 1 udp 16777215 192.0.2.6 21731 typ srflx raddr 0.0.0.0 rport 0"
    val unknown = "candidate:9 1 udp 16777215 192.0.2.7 21732 typ other"
    assertFalse(CallIce.accepts(reflexive))
    assertTrue(CallIce.accepts(reflexive, configured = true))
    assertTrue(CallIce.accepts(relay, configured = true))
    assertTrue(CallIce.accepts(masked, configured = true))
    assertFalse(CallIce.accepts(unknown, configured = true))
    assertFalse(CallIce.accepts("$relay\r\na=$local", configured = true))
    val sdp = "v=0\r\na=$relay\r\na=$reflexive\r\n"
    assertEquals(sdp, CallIce.description("${sdp}a=$unknown\r\n", configured = true))
  }

  @Test
  fun onlyAuthenticatedTurnServersReceiveCredentialsAndDeniedLanUsesRelayOnly() {
    val urls = arrayOf("stun:example.invalid:3478", "turn:example.invalid:3478?transport=udp", "turns:example.invalid:5349?transport=tcp")
    val ice = RippleClient.CallIce(urls, "fixture", "example")
    assertFalse(CallIce.canRelay(null))
    assertTrue(CallIce.canRelay(ice))
    val direct = CallIce.configuration(null, localNetwork = true)
    assertTrue(direct.iceServers.isEmpty())
    assertEquals(PeerConnection.IceTransportsType.ALL, direct.iceTransportsType)
    val normal = CallIce.configuration(ice, localNetwork = true)
    assertEquals(PeerConnection.IceTransportsType.ALL, normal.iceTransportsType)
    assertEquals(3, normal.iceServers.size)
    assertTrue(normal.iceServers.first().username.isEmpty())
    assertTrue(normal.iceServers.first().password.isEmpty())
    val fallback = CallIce.configuration(ice, localNetwork = false)
    assertEquals(PeerConnection.IceTransportsType.RELAY, fallback.iceTransportsType)
    assertEquals(2, fallback.iceServers.size)
    for (item in fallback.iceServers) {
      assertEquals("fixture", item.username)
      assertEquals("example", item.password)
      assertEquals(PeerConnection.TlsCertPolicy.TLS_CERT_POLICY_SECURE, item.tlsCertPolicy)
    }
  }

  @Test
  fun embeddedCandidatesFollowTheSameRuleAndPreserveTheFinalSdpTerminator() {
    val input = "v=0\r\na=$local\r\na=$relay\r\na=$masked\r\na=end-of-candidates\r\n"
    assertEquals("v=0\r\na=$local\r\na=$masked\r\na=end-of-candidates\r\n", CallIce.description(input))
  }
}
