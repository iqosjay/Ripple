package com.roy.android.ripple.webrtctest

import android.app.Activity
import android.app.Instrumentation
import android.os.Bundle
import android.os.SystemClock
import com.roy.android.ripple.modules.call.applyMute
import java.io.Closeable
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.abs
import org.webrtc.DataChannel
import org.webrtc.IceCandidate
import org.webrtc.JavaI420Buffer
import org.webrtc.Logging
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RtpTransceiver
import org.webrtc.SdpObserver
import org.webrtc.SessionDescription
import org.webrtc.SoftwareVideoDecoderFactory
import org.webrtc.SoftwareVideoEncoderFactory
import org.webrtc.VideoFrame
import org.webrtc.VideoTrack

// A separate, test-only APK. Neither peer can acquire a microphone or a camera.
// From Client_Android, run gradlew -p tools/webrtc_loopback assembleDebug, install the test APK
// with adb -s <x86_64 emulator> install -t, then run the following instrument on the same emulator.
// am instrument -w -r com.roy.android.ripple.webrtctest/.Loopback
class Loopback : Instrumentation() {
  override fun onCreate(arguments: Bundle?) {
    super.onCreate(arguments)
    start()
  }

  override fun onStart() {
    val result = Bundle()
    try {
      val options = PeerConnectionFactory.InitializationOptions.builder(targetContext.applicationContext)
        .setInjectableLogger({ _, _, _ -> }, Logging.Severity.LS_NONE)
        .createInitializationOptions()
      PeerConnectionFactory.initialize(options)
      val network = PeerConnectionFactory.Options().apply {
        this.disableNetworkMonitor = true
        this.networkIgnoreMask = PeerConnectionFactory.Options.ADAPTER_TYPE_LOOPBACK.inv()
      }
      val factory = PeerConnectionFactory.builder()
        .setOptions(network)
        .setVideoEncoderFactory(SoftwareVideoEncoderFactory())
        .setVideoDecoderFactory(SoftwareVideoDecoderFactory())
        .createPeerConnectionFactory()
      try {
        checkMicrophone(factory, result)
        Endpoint(factory, 64, 192).use { left ->
          Endpoint(factory, 192, 64).use { right ->
            negotiate(left, right)
            result.putString("frames", "left=${left.decoded.get()} right=${right.decoded.get()}")
          }
        }
      } finally {
        factory.dispose()
      }
      result.putString("loopback", "PASS")
      finish(Activity.RESULT_OK, result)
    } catch (x: Throwable) {
      result.putString("loopback", "FAIL")
      result.putString("error", x.stackTraceToString())
      finish(Activity.RESULT_CANCELED, result)
    }
  }

  private fun checkMicrophone(factory: PeerConnectionFactory, result: Bundle) {
    val source = factory.createAudioSource(MediaConstraints())
    try {
      val track = factory.createAudioTrack("microphone", source)
      try {
        check(track.enabled())
        result.putBoolean("alreadyEnabledResult", track.setEnabled(true))
        for (muted in listOf(false, true, true, false, false)) {
          track.applyMute(muted)
          check(muted != track.enabled())
        }
        result.putString("mute", "PASS")
      } finally {
        track.dispose()
      }
    } finally {
      source.dispose()
    }
  }

  private fun negotiate(left: Endpoint, right: Endpoint) {
    val offer = requireNotNull(description { left.connection.createOffer(it, MediaConstraints()) })
    description { left.connection.setLocalDescription(it, offer) }
    description { right.connection.setRemoteDescription(it, offer) }
    val answer = requireNotNull(description { right.connection.createAnswer(it, MediaConstraints()) })
    description { right.connection.setLocalDescription(it, answer) }
    description { left.connection.setRemoteDescription(it, answer) }

    val deadline = SystemClock.elapsedRealtime() + 15_000L
    while (SystemClock.elapsedRealtime() < deadline) {
      left.step(right)
      right.step(left)
      if (left.ready && right.ready) {
        return
      }
      Thread.sleep(100L)
    }
    error("Missing media after 15 s. Left $left. Right $right")
  }

  private class Endpoint(factory: PeerConnectionFactory, private val luma: Int, private val expected: Int) : Closeable, PeerConnection.Observer {
    private val candidates = ConcurrentLinkedQueue<IceCandidate>()
    private val source = factory.createVideoSource(false)
    private val track = factory.createVideoTrack("pattern-$luma", source)
    private var routed = 0
    val decoded = AtomicInteger()
    val connection = requireNotNull(factory.createPeerConnection(PeerConnection.RTCConfiguration(emptyList()).apply {
      this.sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
      this.bundlePolicy = PeerConnection.BundlePolicy.MAXBUNDLE
    }, this))
    val ready get() = 0 < routed && PeerConnection.PeerConnectionState.CONNECTED == connection.connectionState() && 3 <= decoded.get()

    init {
      connection.setAudioPlayout(false)
      connection.setAudioRecording(false)
      connection.addTrack(track, listOf("synthetic-$luma"))
      source.capturerObserver.onCapturerStarted(true)
    }

    private fun fill(buffer: ByteBuffer, value: Int) {
      buffer.put(ByteArray(buffer.remaining()) { value.toByte() })
    }

    fun step(other: Endpoint) {
      while (true) {
        val candidate = candidates.poll() ?: break
        check(other.connection.addIceCandidate(candidate))
        ++routed
      }
      val data = JavaI420Buffer.allocate(160, 120)
      val frame = VideoFrame(data, 0, SystemClock.elapsedRealtimeNanos())
      try {
        fill(data.dataY, luma)
        fill(data.dataU, 128)
        fill(data.dataV, 128)
        source.capturerObserver.onFrameCaptured(frame)
      } finally {
        frame.release()
      }
    }

    override fun onTrack(transceiver: RtpTransceiver) {
      val video = transceiver.receiver.track() as? VideoTrack ?: return
      video.addSink { frame ->
        val data = frame.buffer.toI420() ?: return@addSink
        try {
          // Distinct luma per direction catches accidental local preview loopback.
          val sample = data.dataY.get(data.strideY * (data.height / 2) + data.width / 2).toInt() and 255
          if (8 >= abs(sample - expected)) {
            decoded.incrementAndGet()
          }
        } finally {
          data.release()
        }
      }
    }

    override fun onIceCandidate(candidate: IceCandidate) {
      val host = candidate.sdp.split(' ').getOrNull(4)
      if ("127.0.0.1" == host || "::1" == host) {
        candidates.offer(candidate)
      }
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

    override fun toString() = "state=${connection.connectionState()} routed=$routed decoded=${decoded.get()}"

    override fun close() {
      source.capturerObserver.onCapturerStopped()
      connection.dispose()
      track.dispose()
      source.dispose()
    }
  }
}

internal fun description(operation: (SdpObserver) -> Unit): SessionDescription? {
  val done = CountDownLatch(1)
  var result: SessionDescription? = null
  var failure: String? = null
  operation(object : SdpObserver {
    override fun onCreateSuccess(description: SessionDescription) {
      result = description
      done.countDown()
    }

    override fun onSetSuccess() = done.countDown()

    override fun onCreateFailure(message: String) {
      failure = message
      done.countDown()
    }

    override fun onSetFailure(message: String) = onCreateFailure(message)
  })
  check(done.await(5, TimeUnit.SECONDS)) { "Timed out waiting for SDP" }
  check(null == failure) { failure.orEmpty() }
  return result
}
