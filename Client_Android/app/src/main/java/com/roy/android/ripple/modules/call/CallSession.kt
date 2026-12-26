package com.roy.android.ripple.modules.call

// Numeric values follow Protocol/ripple/v1/call.proto.
internal object CallWire {
  const val VOICE = 1
  const val VIDEO = 2
  const val RINGING = 1
  const val ACCEPTED = 2
  const val REJECTED = 3
  const val CANCELLED = 4
  const val ENDED = 5
  const val MISSED = 6
  const val BUSY = 7
  const val OFFER = 3
  const val ANSWER = 4
  const val ICE = 5
}

internal enum class CallPhase { PERMISSION, DIALING, RINGING, INCOMING, ACCEPTING, CONNECTING, CONNECTED }

// Keep requested visibility separate from the last server acknowledgement. A watch RPC can
// complete after the app has stopped or resumed, and a rotation must not unregister a live call.
internal class CallSubscription {
  var foreground = false
    private set
  var watching = false
    private set
  var unsupported = false
    private set
  val pending get() = !unsupported && foreground != watching

  fun attach() {
    foreground = true
  }

  fun detach(rotating: Boolean) {
    if (!rotating) {
      foreground = false
    }
  }

  fun acknowledge(enabled: Boolean, success: Boolean) {
    watching = enabled && success
    unsupported = !success
  }

  fun disconnected() {
    watching = false
    unsupported = false
  }
}

internal class CallSession(val id: ByteArray, val peer: Int, val video: Boolean, val caller: Boolean) {
  val kind = if (video) { CallWire.VIDEO } else { CallWire.VOICE }
  var phase = if (caller) { CallPhase.PERMISSION } else { CallPhase.INCOMING }
  var muted = false
  var speaker = video
  var connectedAt = 0L
  var receivingVideo = false
  var dialSent = false
  var accepted = false
  private var received = 0L
  private var sent = 0L
  private var description = false

  fun matches(key: ByteArray, user: Int, type: Int) = peer == user && type == kind && id.contentEquals(key)

  fun canConnect() = if (caller) { dialSent } else { CallPhase.ACCEPTING == phase || accepted }

  fun nextSequence() = ++sent

  // A gap would leave WebRTC with incomplete negotiation state. Repeated ICE is not a new offer.
  fun receive(sequence: Long, type: Int): Boolean {
    if (!accepted || received + 1 != sequence) {
      return false
    }
    val expected = if (caller) { CallWire.ANSWER } else { CallWire.OFFER }
    if (CallWire.ICE != type) {
      if (description || expected != type) {
        return false
      }
      description = true
    }
    received = sequence
    return true
  }

  // Resolve at send time. Accept can finish on the network thread while the user hangs up.
  fun terminalState(): Int = when {
    accepted -> CallWire.ENDED
    !caller  -> CallWire.REJECTED
    dialSent -> CallWire.CANCELLED
    else     -> 0
  }
}
