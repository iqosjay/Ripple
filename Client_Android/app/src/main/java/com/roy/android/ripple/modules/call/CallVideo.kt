package com.roy.android.ripple.modules.call

import android.content.Context
import androidx.annotation.MainThread
import org.webrtc.Camera1Enumerator
import org.webrtc.Camera2Enumerator
import org.webrtc.CameraEnumerator
import org.webrtc.CameraVideoCapturer
import org.webrtc.EglBase
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RendererCommon
import org.webrtc.SurfaceTextureHelper
import org.webrtc.SurfaceViewRenderer
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import org.webrtc.VideoSource
import org.webrtc.VideoTrack

// A virtual page may be rebuilt during a call. Tracks retain these sinks, never the page's views.
internal class CallVideo(onRemoteVideo: () -> Unit) {
  private class Sink(private var first: (() -> Unit)? = null) : VideoSink {
    private var renderer: SurfaceViewRenderer? = null

    @Synchronized
    override fun onFrame(frame: VideoFrame) {
      // A receive-only peer has no frames. Keep the contact visible instead of an empty stage.
      first?.invoke()
      first = null
      renderer?.onFrame(frame)
    }

    @MainThread
    fun connect(view: SurfaceViewRenderer, egl: EglBase.Context, mirror: Boolean) {
      view.init(egl, null)
      synchronized(this) { renderer = view }
      view.setScalingType(RendererCommon.ScalingType.SCALE_ASPECT_FILL)
      view.setMirror(mirror)
    }

    @MainThread
    fun disconnect() {
      val old = synchronized(this) {
        val view = renderer
        renderer = null
        view
      }
      runCatching { old?.release() }
    }
  }

  private val preview = Sink()
  private val playback = Sink(onRemoteVideo)
  private var context: EglBase.Context? = null
  private var local: SurfaceViewRenderer? = null
  private var remote: SurfaceViewRenderer? = null
  private var front = true

  @MainThread
  fun attach(local: SurfaceViewRenderer, remote: SurfaceViewRenderer) {
    if (this.local === local && this.remote === remote) {
      return
    }
    detach()
    this.local = local
    this.remote = remote
    context?.let { connect(it) }
  }

  @MainThread
  fun connect(egl: EglBase.Context) {
    context = egl
    local?.let { preview.connect(it, egl, front) }
    remote?.let { playback.connect(it, egl, false) }
  }

  @MainThread
  fun mirror(front: Boolean) {
    this.front = front
    local?.setMirror(front)
  }

  @MainThread
  fun detach() {
    preview.disconnect()
    playback.disconnect()
    local = null
    remote = null
  }

  private var camera: CameraVideoCapturer? = null
  private var texture: SurfaceTextureHelper? = null
  private var source: VideoSource? = null
  private var outgoing: VideoTrack? = null
  private var incoming: VideoTrack? = null
  private var switchable = false

  fun start(
    app: Context,
    factory: PeerConnectionFactory,
    peer: PeerConnection,
    egl: EglBase.Context,
    fail: () -> Unit,
    facing: (Boolean) -> Unit
  ) {
    val devices: CameraEnumerator = if (Camera2Enumerator.isSupported(app)) { Camera2Enumerator(app) } else { Camera1Enumerator(true) }
    val names = devices.deviceNames
    switchable = 1 < names.size
    val name = names.firstOrNull { devices.isFrontFacing(it) } ?: names.first()
    val events = object : CameraVideoCapturer.CameraEventsHandler {
      override fun onCameraError(error: String) = fail()
      override fun onCameraDisconnected() = fail()
      override fun onCameraFreezed(error: String) = fail()
      override fun onCameraOpening(cameraName: String) = Unit
      override fun onFirstFrameAvailable() = Unit
      override fun onCameraClosed() = Unit
    }
    val capturer = requireNotNull(devices.createCapturer(name, events))
    camera = capturer
    val helper = requireNotNull(SurfaceTextureHelper.create("RippleCamera", egl))
    texture = helper
    val input = factory.createVideoSource(false)
    source = input
    capturer.initialize(helper, app, input.capturerObserver)
    val track = factory.createVideoTrack("ripple-video", input)
    outgoing = track
    track.addSink(preview)
    peer.addTrack(track, listOf("ripple"))
    facing(devices.isFrontFacing(name))
    capturer.startCapture(1280, 720, 24)
  }

  fun receive(peer: PeerConnection) {
    // getReceivers() invalidates previous wrappers. Read it once after the remote description is set.
    val track = peer.receivers.firstNotNullOfOrNull { it.track() as? VideoTrack } ?: return
    incoming = track
    track.addSink(playback)
  }

  fun switchCamera(facing: (Boolean) -> Unit) {
    if (switchable) {
      camera?.switchCamera(object : CameraVideoCapturer.CameraSwitchHandler {
        override fun onCameraSwitchDone(isFrontCamera: Boolean) = facing(isFrontCamera)
        override fun onCameraSwitchError(error: String) = Unit
      })
    }
  }

  fun stop() {
    runCatching { incoming?.removeSink(playback) }
    runCatching { outgoing?.removeSink(preview) }
    runCatching { camera?.stopCapture() }
    runCatching { camera?.dispose() }
    runCatching { texture?.dispose() }
    runCatching { outgoing?.dispose() }
    runCatching { source?.dispose() }
    incoming = null
    outgoing = null
    camera = null
    texture = null
    source = null
  }
}
