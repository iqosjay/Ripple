package com.roy.android.ripple.modules.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CallSessionTest {
  private val id = ByteArray(16) { it.toByte() }

  @Test
  fun watchAcknowledgementsMayArriveAfterStopOrResume() {
    val subscription = CallSubscription()
    assertFalse(subscription.pending)
    subscription.attach()
    assertTrue(subscription.pending)
    subscription.detach(rotating = false)
    subscription.acknowledge(enabled = true, success = true)
    assertFalse(subscription.foreground)
    assertTrue(subscription.pending)
    subscription.attach()
    subscription.acknowledge(enabled = false, success = true)
    assertTrue(subscription.pending)
    subscription.acknowledge(enabled = true, success = true)
    assertFalse(subscription.pending)
    assertTrue(subscription.watching)
  }

  @Test
  fun rotationPreservesSubscriptionAndReconnectRetriesUnsupportedServersOnce() {
    val subscription = CallSubscription()
    subscription.attach()
    subscription.acknowledge(enabled = true, success = true)
    subscription.detach(rotating = true)
    assertTrue(subscription.foreground)
    assertTrue(subscription.watching)
    assertFalse(subscription.pending)
    subscription.attach()
    subscription.disconnected()
    assertFalse(subscription.watching)
    assertTrue(subscription.pending)
    subscription.acknowledge(enabled = true, success = false)
    assertTrue(subscription.unsupported)
    assertFalse(subscription.pending)
    subscription.disconnected()
    assertTrue(subscription.pending)
    subscription.detach(rotating = false)
    assertFalse(subscription.pending)
  }

  @Test
  fun remoteAcceptanceAloneDoesNotAuthorizeCapture() {
    val caller = CallSession(id, 12, video = false, caller = true)
    val receiver = CallSession(id, 34, video = true, caller = false)
    assertFalse(caller.canConnect())
    assertFalse(receiver.canConnect())
    receiver.phase = CallPhase.PERMISSION
    assertFalse(receiver.canConnect())
    receiver.phase = CallPhase.ACCEPTING
    assertTrue(receiver.canConnect())
    caller.dialSent = true
    assertTrue(caller.canConnect())
  }

  @Test
  fun incomingAndOutgoingUseDifferentTerminalStates() {
    val caller = CallSession(id, 12, video = true, caller = true)
    val peer = CallSession(id, 34, video = true, caller = false)
    assertEquals(0, caller.terminalState())
    caller.dialSent = true
    assertEquals(CallWire.CANCELLED, caller.terminalState())
    assertEquals(CallWire.REJECTED, peer.terminalState())
    for (session in listOf(caller, peer)) {
      session.accepted = true
      assertEquals(CallWire.ENDED, session.terminalState())
    }
  }

  @Test
  fun signalingIsStrictlySequencedPerDirectionAndAcceptsEarlyIce() {
    val call = CallSession(id, 12, video = false, caller = true)
    assertFalse(call.receive(1, CallWire.ANSWER))
    call.accepted = true
    assertEquals(1L, call.nextSequence())
    assertTrue(call.receive(1, CallWire.ICE))
    assertFalse(call.receive(1, CallWire.ICE))
    assertFalse(call.receive(3, CallWire.ANSWER))
    assertFalse(call.receive(2, CallWire.OFFER))
    assertTrue(call.receive(2, CallWire.ANSWER))
    assertFalse(call.receive(3, CallWire.ANSWER))
    assertTrue(call.receive(3, CallWire.ICE))
    assertEquals(2L, call.nextSequence())
  }

  @Test
  fun callsCannotShareSignalingOrRoles() {
    val call = CallSession(id, 12, video = true, caller = false)
    assertTrue(call.matches(id.copyOf(), 12, CallWire.VIDEO))
    assertFalse(call.matches(ByteArray(16), 12, CallWire.VIDEO))
    assertFalse(call.matches(id, 13, CallWire.VIDEO))
    assertFalse(call.matches(id, 12, CallWire.VOICE))
    call.accepted = true
    assertFalse(call.receive(1, CallWire.ANSWER))
    assertTrue(call.receive(1, CallWire.OFFER))
  }
}
