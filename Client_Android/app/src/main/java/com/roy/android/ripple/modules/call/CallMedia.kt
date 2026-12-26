package com.roy.android.ripple.modules.call

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import androidx.annotation.MainThread
import com.roy.android.ripple.core.RippleClient
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit
import org.webrtc.AudioSource
import org.webrtc.AudioTrack
import org.webrtc.DataChannel
import org.webrtc.DefaultVideoDecoderFactory
import org.webrtc.DefaultVideoEncoderFactory
import org.webrtc.EglBase
import org.webrtc.IceCandidate
import org.webrtc.Logging
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.SdpObserver
import org.webrtc.SessionDescription
import org.webrtc.SurfaceViewRenderer
import org.webrtc.audio.JavaAudioDeviceModule

// One accepted private call. The controller owns consent, signaling RPCs and the setup deadline.
internal class CallMedia(context: Context, private val video: Boolean, private val listener: Listener) {
  interface Listener {
    fun onOffer(sdp: String)
    fun onAnswer(sdp: String)
    fun onIce(mid: String, index: Int, candidate: String)
    fun onConnected()
    fun onRemoteVideo()
    fun onFailure()
    fun onLevel(level: Float)
  }

  private companion object {
    // Serializing teardown and setup prevents a rapid redial from competing for the old camera.
    val worker = ScheduledThreadPoolExecutor(1) { task -> Thread(task, "RippleWebRTC") }.apply {
      this.removeOnCancelPolicy = true
      this.setKeepAliveTime(30L, TimeUnit.SECONDS)
      this.allowCoreThreadTimeOut(true)
    }
    var initialized = false
    const val MAX_PENDING_ICE = 128

    fun initialize(app: Context) {
      if (!initialized) {
        val options = PeerConnectionFactory.InitializationOptions.builder(app)
          .setInjectableLogger({ _, _, _ -> }, Logging.Severity.LS_NONE)
          .createInitializationOptions()
        PeerConnectionFactory.initialize(options)
        initialized = true
      }
    }
  }

  private val app = context.applicationContext
  private val main = Handler(Looper.getMainLooper())
  private val route = CallAudio(app, ::fail)
  private val camera = if (video) { CallVideo { deliver(listener::onRemoteVideo) } } else { null }
  private val disconnected = Runnable { fail() }
  private var started = false
  private var connected = false
  private var speaker = video
  @Volatile private var muted = false
  @Volatile private var closed = false
  private val meter = MicrophoneMeter(worker) { level ->
    deliver {
      if (!muted) {
        listener.onLevel(level)
      }
    }
  }

  // The fields below belong to the media worker, including all SDP and candidate ordering state.
  private var egl: EglBase? = null
  private var module: JavaAudioDeviceModule? = null
  private var factory: PeerConnectionFactory? = null
  private var peer: PeerConnection? = null
  private var audio: AudioSource? = null
  private var microphone: AudioTrack? = null
  private var caller = false
  private var configured = false
  private var localSent = false
  private var remoteSet = false
  private var pendingDescription: SessionDescription? = null
  private val outgoing = ArrayList<IceCandidate>()
  private val incoming = ArrayList<IceCandidate>()

  private fun deliver(action: () -> Unit) {
    if (!closed) {
      main.post {
        if (!closed) {
          action()
        }
      }
    }
  }

  private fun work(action: () -> Unit) {
    if (!closed) {
      worker.execute {
        if (!closed) {
          try {
            action()
          } catch (x: Throwable) {
            fail()
          }
        }
      }
    }
  }

  private fun fail() {
    deliver {
      close()
      listener.onFailure()
    }
  }

  @MainThread
  fun start(caller: Boolean, ice: RippleClient.CallIce?, localNetwork: Boolean) {
    if (closed || started) {
      return
    }
    started = true
    if (PackageManager.PERMISSION_GRANTED != app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) ||
      video && PackageManager.PERMISSION_GRANTED != app.checkSelfPermission(Manifest.permission.CAMERA)) {
      fail()
      return
    }
    try {
      route.start(speaker)
    } catch (x: Throwable) {
      fail()
      return
    }
    work { open(caller, ice, localNetwork) }
  }

  private fun open(caller: Boolean, ice: RippleClient.CallIce?, localNetwork: Boolean) {
    this.caller = caller
    initialize(app)
    if (closed) {
      return
    }
    val sound = route.createModule(worker, meter::accept)
    module = sound
    sound.setMicrophoneMute(muted)
    val builder = PeerConnectionFactory.builder().setAudioDeviceModule(sound)
    if (video) {
      val base = EglBase.create()
      egl = base
      val shared = base.eglBaseContext
      builder.setVideoEncoderFactory(DefaultVideoEncoderFactory(shared, true, false))
      builder.setVideoDecoderFactory(DefaultVideoDecoderFactory(shared))
      deliver {
        try {
          camera?.connect(shared)
        } catch (x: Throwable) {
          fail()
        }
      }
    }
    val engine = builder.createPeerConnectionFactory()
    factory = engine
    if (closed) {
      return
    }
    val config = CallIce.configuration(ice, localNetwork)
    configured = config.iceServers.isNotEmpty()
    val connection = requireNotNull(engine.createPeerConnection(config, events))
    peer = connection
    val source = engine.createAudioSource(MediaConstraints())
    audio = source
    val track = engine.createAudioTrack("ripple-audio", source)
    microphone = track
    track.applyMute(muted)
    connection.addTrack(track, listOf("ripple"))
    if (!closed && null != camera) {
      camera.start(app, engine, connection, requireNotNull(egl).eglBaseContext, ::fail, ::facing)
    }
    if (closed) {
      return
    }
    if (caller) {
      connection.createOffer(DescriptionObserver(created = ::publish), MediaConstraints())
    }
    applyRemote()
  }

  private inner class DescriptionObserver(
    private val created: (SessionDescription) -> Unit = {},
    private val applied: () -> Unit = {}
  ) : SdpObserver {
    override fun onCreateSuccess(description: SessionDescription) = work { created(description) }
    override fun onSetSuccess() = work(applied)
    override fun onCreateFailure(error: String) = fail()
    override fun onSetFailure(error: String) = fail()
  }

  private fun publish(description: SessionDescription) {
    val connection = requireNotNull(peer)
    connection.setLocalDescription(DescriptionObserver(applied = {
      val sdp = CallIce.description(description.description, configured)
      deliver {
        if (caller) {
          listener.onOffer(sdp)
        } else {
          listener.onAnswer(sdp)
        }
      }
      localSent = true
      outgoing.forEach(::sendCandidate)
      outgoing.clear()
      applyRemote()
    }), description)
  }

  @MainThread
  fun receiveOffer(sdp: String) = receive(SessionDescription.Type.OFFER, sdp)

  @MainThread
  fun receiveAnswer(sdp: String) = receive(SessionDescription.Type.ANSWER, sdp)

  private fun receive(type: SessionDescription.Type, sdp: String) {
    work {
      check(null == pendingDescription && !remoteSet)
      pendingDescription = SessionDescription(type, CallIce.description(sdp, configured))
      applyRemote()
    }
  }

  private fun applyRemote() {
    val connection = peer ?: return
    val description = pendingDescription ?: return
    if (caller && !localSent) {
      return
    }
    check(description.type == if (caller) { SessionDescription.Type.ANSWER } else { SessionDescription.Type.OFFER })
    pendingDescription = null
    connection.setRemoteDescription(DescriptionObserver(applied = {
      remoteSet = true
      camera?.receive(connection)
      incoming.forEach { connection.addIceCandidate(it) }
      incoming.clear()
      if (!caller) {
        connection.createAnswer(DescriptionObserver(created = ::publish), MediaConstraints())
      }
    }), description)
  }

  @MainThread
  fun receiveIce(mid: String, index: Int, candidate: String) {
    work {
      if (!CallIce.accepts(candidate, configured)) {
        return@work
      }
      val ice = IceCandidate(mid, index, candidate)
      if (remoteSet) {
        // A stale interface can reject one candidate while another pair still connects.
        requireNotNull(peer).addIceCandidate(ice)
      } else {
        check(MAX_PENDING_ICE > incoming.size)
        incoming.add(ice)
      }
    }
  }

  private fun sendCandidate(candidate: IceCandidate) {
    deliver { listener.onIce(candidate.sdpMid.orEmpty(), candidate.sdpMLineIndex, candidate.sdp) }
  }

  private val events = object : PeerConnection.Observer {
    override fun onIceCandidate(candidate: IceCandidate) {
      work {
        if (!CallIce.accepts(candidate.sdp, configured)) {
          return@work
        }
        if (localSent) {
          sendCandidate(candidate)
        } else {
          check(MAX_PENDING_ICE > outgoing.size)
          outgoing.add(candidate)
        }
      }
    }

    override fun onConnectionChange(state: PeerConnection.PeerConnectionState) {
      deliver {
        when (state) {
          PeerConnection.PeerConnectionState.CONNECTED    -> {
            main.removeCallbacks(disconnected)
            if (!connected) {
              connected = true
              listener.onConnected()
            }
          }
          PeerConnection.PeerConnectionState.DISCONNECTED -> {
            main.removeCallbacks(disconnected)
            main.postDelayed(disconnected, 12_000L)
          }
          PeerConnection.PeerConnectionState.FAILED,
          PeerConnection.PeerConnectionState.CLOSED       -> fail()
          else                                            -> Unit
        }
      }
    }

    override fun onIceConnectionChange(state: PeerConnection.IceConnectionState) = Unit
    override fun onSignalingChange(state: PeerConnection.SignalingState) = Unit
    override fun onIceConnectionReceivingChange(receiving: Boolean) = Unit
    override fun onIceGatheringChange(state: PeerConnection.IceGatheringState) = Unit
    override fun onIceCandidatesRemoved(candidates: Array<out IceCandidate>) = Unit
    override fun onAddStream(stream: MediaStream) = Unit
    override fun onRemoveStream(stream: MediaStream) = Unit
    override fun onDataChannel(channel: DataChannel) = Unit
    override fun onRenegotiationNeeded() = Unit
  }

  @MainThread
  fun attach(local: SurfaceViewRenderer, remote: SurfaceViewRenderer) {
    if (!closed) {
      try {
        camera?.attach(local, remote)
      } catch (x: Throwable) {
        fail()
      }
    }
  }

  @MainThread
  fun detach() {
    camera?.detach()
  }

  @MainThread
  fun setMuted(muted: Boolean) {
    if (closed) {
      return
    }
    this.muted = muted
    meter.enabled = !muted
    if (muted) {
      listener.onLevel(0f)
    }
    work {
      module?.setMicrophoneMute(muted)
      microphone?.applyMute(muted)
    }
  }

  @MainThread
  fun setSpeaker(speaker: Boolean) {
    if (!closed) {
      this.speaker = speaker
      try {
        route.setSpeaker(speaker)
      } catch (x: Throwable) {
        fail()
      }
    }
  }

  private fun facing(front: Boolean) = deliver { camera?.mirror(front) }

  @MainThread
  fun switchCamera() = work { camera?.switchCamera(::facing) }

  @MainThread
  fun close() {
    if (closed) {
      return
    }
    closed = true
    meter.enabled = false
    main.removeCallbacksAndMessages(null)
    detach()
    route.close()
    // Never dispose a peer inside a WebRTC callback or block the UI waiting for camera shutdown.
    worker.execute {
      runCatching { module?.setMicrophoneMute(true) }
      runCatching { peer?.close() }
      camera?.stop()
      runCatching { peer?.dispose() }
      runCatching { microphone?.dispose() }
      runCatching { audio?.dispose() }
      runCatching { module?.release() }
      runCatching { factory?.dispose() }
      runCatching { egl?.release() }
      incoming.clear()
      outgoing.clear()
      pendingDescription = null
      peer = null
      microphone = null
      audio = null
      module = null
      factory = null
      egl = null
    }
  }
}
