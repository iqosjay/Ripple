package com.roy.android.ripple.webrtctest

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import com.roy.android.ripple.modules.call.CallMedia
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.webrtc.DataChannel
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.MediaStreamTrack
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RtpTransceiver
import org.webrtc.SessionDescription

// Audio focus on API 35+ needs a foreground window. Only the dedicated voice test APK has one.
class VoiceHost : Activity()

// Only run with the host microphone disabled (-no-audio). No accounts or external signaling.
// Use an emulator with a connected virtual Wi-Fi network. The two peers exchange only local ICE.
// gradlew -p tools/webrtc_loopback assembleVoice
// adb -s <emulator> install -t -g -r <voice APK>
// adb -s <emulator> shell am instrument -w -r com.roy.android.ripple.webrtctest/.VoiceLoopback
class VoiceLoopback : Instrumentation() {
  override fun onCreate(arguments: Bundle?) {
    super.onCreate(arguments)
    start()
  }

  override fun onStart() {
    val result = Bundle()
    try {
      check("ranchu" == Build.HARDWARE && "x86_64" in Build.SUPPORTED_ABIS)
      val activity = startActivitySync(Intent(targetContext, VoiceHost::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
      try {
        waitForIdleSync()
        exercise(activity, outgoing = true)
        result.putString("outgoing", "PASS")
        exercise(activity, outgoing = false)
        result.putString("incoming", "PASS")
        result.putString("voice", "PASS")
      } finally {
        runOnMainSync { activity.finish() }
      }
      finish(Activity.RESULT_OK, result)
    } catch (x: Throwable) {
      result.putString("voice", "FAIL")
      result.putString("error", x.stackTraceToString())
      finish(Activity.RESULT_CANCELED, result)
    }
  }

  private fun exercise(activity: Activity, outgoing: Boolean) {
    val receiver = Receiver()
    val media = CallMedia(activity, false, receiver)
    try {
      runOnMainSync { media.start(outgoing, null, true) }
      // The first offer confirms CallMedia has finished initializing the native library.
      val offer = if (outgoing) { receiver.awaitDescription(SessionDescription.Type.OFFER) } else { null }
      val factory = PeerConnectionFactory.builder().createPeerConnectionFactory()
      try {
        val connection = requireNotNull(factory.createPeerConnection(PeerConnection.RTCConfiguration(emptyList()), receiver))
        try {
          connection.setAudioPlayout(false)
          connection.setAudioRecording(false)
          receiver.negotiate(connection, media, offer)
          receiver.waitForAudio(connection, media)
          for (mute in listOf(true, true, false, false)) {
            runOnMainSync { media.setMuted(mute) }
            SystemClock.sleep(200)
            receiver.checkHealthy()
          }
          receiver.waitForAudio(connection, media)
        } finally {
          connection.dispose()
        }
      } finally {
        factory.dispose()
      }
    } finally {
      runOnMainSync { media.close() }
    }
  }

  private inner class Receiver : CallMedia.Listener, PeerConnection.Observer {
    private val ready = CountDownLatch(1)
    private val local = ConcurrentLinkedQueue<IceCandidate>()
    private val remote = ConcurrentLinkedQueue<IceCandidate>()
    private var localSdp: SessionDescription? = null
    private var packets = 0L
    @Volatile private var failed = false
    @Volatile private var connected = false

    override fun onOffer(sdp: String) {
      localSdp = SessionDescription(SessionDescription.Type.OFFER, sdp)
      ready.countDown()
    }

    override fun onAnswer(sdp: String) {
      localSdp = SessionDescription(SessionDescription.Type.ANSWER, sdp)
      ready.countDown()
    }

    override fun onIce(mid: String, index: Int, candidate: String) {
      remote.add(IceCandidate(mid, index, candidate))
    }

    override fun onConnected() {
      connected = true
    }

    override fun onFailure() {
      failed = true
      ready.countDown()
    }

    override fun onLevel(level: Float) = Unit
    override fun onRemoteVideo() = error("Unexpected video")
    override fun onIceCandidate(candidate: IceCandidate) {
      local.add(candidate)
    }

    override fun onIceConnectionChange(state: PeerConnection.IceConnectionState) = Unit
    override fun onSignalingChange(state: PeerConnection.SignalingState) = Unit
    override fun onIceConnectionReceivingChange(receiving: Boolean) = Unit
    override fun onIceGatheringChange(state: PeerConnection.IceGatheringState) = Unit
    override fun onIceCandidatesRemoved(items: Array<out IceCandidate>) = Unit
    override fun onAddStream(stream: MediaStream) = Unit
    override fun onRemoveStream(stream: MediaStream) = Unit
    override fun onDataChannel(channel: DataChannel) = Unit
    override fun onRenegotiationNeeded() = Unit

    fun awaitDescription(type: SessionDescription.Type): SessionDescription {
      check(ready.await(10, TimeUnit.SECONDS))
      checkHealthy()
      return requireNotNull(localSdp).also { check(type == it.type) }
    }

    fun checkHealthy() = check(!failed) { "CallMedia reported a failure" }

    fun negotiate(peer: PeerConnection, media: CallMedia, offer: SessionDescription?) {
      if (null != offer) {
        description { peer.setRemoteDescription(it, offer) }
        val answer = requireNotNull(description { peer.createAnswer(it, MediaConstraints()) })
        description { peer.setLocalDescription(it, answer) }
        runOnMainSync { media.receiveAnswer(answer.description) }
      } else {
        val direction = RtpTransceiver.RtpTransceiverDirection.RECV_ONLY
        peer.addTransceiver(MediaStreamTrack.MediaType.MEDIA_TYPE_AUDIO, RtpTransceiver.RtpTransceiverInit(direction))
        val localOffer = requireNotNull(description { peer.createOffer(it, MediaConstraints()) })
        description { peer.setLocalDescription(it, localOffer) }
        runOnMainSync { media.receiveOffer(localOffer.description) }
        val answer = awaitDescription(SessionDescription.Type.ANSWER)
        description { peer.setRemoteDescription(it, answer) }
      }
    }

    fun waitForAudio(peer: PeerConnection, media: CallMedia) {
      val deadline = SystemClock.elapsedRealtime() + 15_000L
      val previous = packets
      var sent = 0
      var received = 0
      while (SystemClock.elapsedRealtime() < deadline) {
        checkHealthy()
        while (true) {
          val candidate = remote.poll() ?: break
          check(peer.addIceCandidate(candidate))
          ++received
        }
        while (true) {
          val candidate = local.poll() ?: break
          ++sent
          runOnMainSync { media.receiveIce(candidate.sdpMid, candidate.sdpMLineIndex, candidate.sdp) }
        }
        if (connected) {
          val done = CountDownLatch(1)
          peer.getStats { stats ->
            for (entry in stats.statsMap.values) {
              if ("inbound-rtp" == entry.type && "audio" == entry.members["kind"]) {
                packets = (entry.members["packetsReceived"] as? Number)?.toLong() ?: 0L
              }
            }
            done.countDown()
          }
          check(done.await(2, TimeUnit.SECONDS))
          if (packets >= previous + 3L) {
            return
          }
        }
        SystemClock.sleep(100L)
      }
      error("No incoming voice. Connected=$connected, state=${peer.connectionState()}, sent=$sent, received=$received, packets=$packets")
    }
  }
}
