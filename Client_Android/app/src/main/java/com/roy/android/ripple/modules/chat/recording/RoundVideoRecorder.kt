package com.roy.android.ripple.modules.chat.recording

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.util.Rational
import android.view.Surface
import android.view.View
import androidx.annotation.MainThread
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.MirrorMode
import androidx.camera.core.Preview
import androidx.camera.core.UseCaseGroup
import androidx.camera.core.ViewPort
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.video.ExperimentalPersistentRecording
import androidx.camera.video.FallbackStrategy
import androidx.camera.video.Quality
import androidx.camera.video.QualitySelector
import androidx.camera.video.Recorder
import androidx.camera.video.Recording
import androidx.camera.video.VideoCapture
import androidx.camera.video.VideoRecordEvent
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import com.roy.android.ripple.modules.theme.themeHost
import java.lang.ref.WeakReference
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

internal class RoundVideoRecorder(
  context: Context,
  private val onLimit: () -> Unit,
  private val onError: () -> Unit
) : DefaultLifecycleObserver {
  private enum class Phase { NEW, STARTING, ACTIVE, LIMITED, FINISHING, CLOSED }

  private val app = context.applicationContext
  private val host = context.themeHost()
  private val main = ContextCompat.getMainExecutor(app)
  private val output = RoundVideoOutput(app)
  private val started = CompletableDeferred<Boolean>()
  private val finalized = CompletableDeferred<Boolean>()
  private var phase = Phase.NEW
  private var provider: ProcessCameraProvider? = null
  private var camera: Camera? = null
  private var stream: Preview? = null
  private var video: VideoCapture<Recorder>? = null
  private var session: Recording? = null
  private var lens = CameraSelector.DEFAULT_FRONT_CAMERA
  private var bothLenses = false
  private val view = PreviewView(context).apply {
    // A TextureView follows the parent outline, unlike a separate SurfaceView layer.
    this.implementationMode = PreviewView.ImplementationMode.COMPATIBLE
    this.scaleType = PreviewView.ScaleType.FILL_CENTER
  }

  val preview: View get() = view
  val recording: Boolean get() = Phase.ACTIVE == phase || Phase.LIMITED == phase
  val canSwitch: Boolean get() = Phase.ACTIVE == phase && bothLenses
  val hasTorch: Boolean get() = Phase.ACTIVE == phase && (camera?.cameraInfo?.hasFlashUnit() ?: false)
  var torchOn = false
    private set

  private fun foreground() = !host.isFinishing && !host.isDestroyed && host.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

  @MainThread
  suspend fun start(): Boolean {
    if (Phase.NEW != phase || !foreground() ||
      PackageManager.PERMISSION_GRANTED != app.checkSelfPermission(Manifest.permission.CAMERA) ||
      PackageManager.PERMISSION_GRANTED != app.checkSelfPermission(Manifest.permission.RECORD_AUDIO)
    ) {
      return false
    }
    phase = Phase.STARTING
    host.lifecycle.addObserver(this)
    var success = false
    try {
      success = withTimeoutOrNull(12.seconds) { openCamera() } ?: false
      return success
    } catch (x: Throwable) {
      if (x !is Exception || x is CancellationException) {
        throw x
      }
      return false
    } finally {
      if (!success) {
        cancel()
      }
    }
  }

  @SuppressLint("MissingPermission")
  @androidx.annotation.OptIn(ExperimentalPersistentRecording::class)
  private suspend fun openCamera(): Boolean {
    val cameras = ProcessCameraProvider.awaitInstance(app)
    if (Phase.STARTING != phase || !foreground()) {
      return false
    }
    provider = cameras
    val front = cameras.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA)
    val rear = cameras.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)
    bothLenses = front && rear
    if (!front && !rear) {
      return false
    }

    val quality = QualitySelector.fromOrderedList(listOf(Quality.HD, Quality.SD), FallbackStrategy.higherQualityOrLowerThan(Quality.SD))
    val recorder = Recorder.Builder().setQualitySelector(quality).setTargetVideoEncodingBitRate(1_600_000).build()
    val pending = withContext(Dispatchers.IO) { output.prepare(recorder) } ?: return false
    if (Phase.STARTING != phase || !foreground()) {
      return false
    }
    val rotation = view.display?.rotation ?: host.window.decorView.display?.rotation ?: Surface.ROTATION_0
    stream = Preview.Builder().setTargetRotation(rotation).build().also {
      it.setSurfaceProvider(view.surfaceProvider)
    }
    video = VideoCapture.Builder(recorder)
      .setMirrorMode(MirrorMode.MIRROR_MODE_ON_FRONT_ONLY)
      .setTargetRotation(rotation)
      .build()
    if (!(front && bind(CameraSelector.DEFAULT_FRONT_CAMERA)) && !(rear && bind(CameraSelector.DEFAULT_BACK_CAMERA))) {
      return false
    }

    val owner = WeakReference(this)
    val destination = output
    val request = pending.withAudioEnabled()
    if (bothLenses) {
      request.asPersistentRecording()
    }
    session = request.start(main) { event ->
      val current = owner.get()
      if (null != current && Phase.CLOSED != current.phase) {
        current.event(event)
      } else if (event is VideoRecordEvent.Finalize) {
        destination.discard()
      }
    }
    return started.await() && recording
  }

  private fun bind(selector: CameraSelector): Boolean {
    val cameras = provider ?: return false
    val feed = stream ?: return false
    val capture = video ?: return false
    val square = ViewPort.Builder(Rational(1, 1), capture.targetRotation).setScaleType(ViewPort.FILL_CENTER).build()
    val group = UseCaseGroup.Builder().addUseCase(feed).addUseCase(capture).setViewPort(square).build()
    camera = try {
      cameras.bindToLifecycle(host, selector, group)
    } catch (x: Throwable) {
      if (x !is IllegalArgumentException && x !is IllegalStateException) {
        throw x
      }
      cameras.unbind(feed, capture)
      // Older encoders may reject square dimensions. Preview and playback still center crop.
      try {
        cameras.bindToLifecycle(host, selector, feed, capture)
      } catch (x: Throwable) {
        if (x !is IllegalArgumentException && x !is IllegalStateException) {
          throw x
        }
        cameras.unbind(feed, capture)
        return false
      }
    }
    lens = selector
    return true
  }

  @MainThread
  fun switchCamera(): Boolean {
    if (!canSwitch || !foreground()) {
      return false
    }
    val previous = lens
    val next = if (CameraSelector.DEFAULT_FRONT_CAMERA == previous) {
      CameraSelector.DEFAULT_BACK_CAMERA
    } else {
      CameraSelector.DEFAULT_FRONT_CAMERA
    }
    try {
      // Keep the same persistent recording and audio track while replacing the camera source.
      unbind()
      if (bind(next)) {
        return true
      }
      bothLenses = false
      if (bind(previous)) {
        return false
      }
    } catch (x: Throwable) {
      if (x !is RuntimeException) {
        throw x
      }
    }
    cancel()
    onError()
    return false
  }

  @MainThread
  fun torch(): Boolean {
    val source = camera ?: return false
    if (!hasTorch || !foreground()) {
      return false
    }
    val enabled = !torchOn
    val result = try {
      source.cameraControl.enableTorch(enabled)
    } catch (x: Throwable) {
      if (x !is RuntimeException) {
        throw x
      }
      return false
    }
    torchOn = enabled
    val owner = WeakReference(this)
    result.addListener({
      try {
        result.get()
      } catch (x: Throwable) {
        if (x !is Exception) {
          throw x
        }
        val active = owner.get()
        if (null != active && source === active.camera && active.torchOn == enabled) {
          active.torchOn = !enabled
        }
      }
    }, main)
    return true
  }

  private fun event(event: VideoRecordEvent) {
    if (!foreground()) {
      cancel()
      return
    }
    // Start reports encoder startup. The first nonempty status confirms that frames reached the muxer.
    if (Phase.STARTING == phase && event is VideoRecordEvent.Status && 0L < event.recordingStats.numBytesRecorded) {
      phase = Phase.ACTIVE
      started.complete(true)
    }
    if (event !is VideoRecordEvent.Finalize) {
      return
    }
    session = null
    releaseCamera()
    val limit = VideoRecordEvent.Finalize.ERROR_DURATION_LIMIT_REACHED == event.error ||
      VideoRecordEvent.Finalize.ERROR_FILE_SIZE_LIMIT_REACHED == event.error
    when (phase) {
      Phase.FINISHING -> finalized.complete(!event.hasError() || limit)
      Phase.ACTIVE    -> {
        if (limit) {
          phase = Phase.LIMITED
          finalized.complete(true)
          onLimit()
        } else {
          cancel()
          onError()
        }
      }
      else            -> cancel()
    }
  }

  @MainThread
  suspend fun finish(): ByteArray? {
    if (!recording) {
      return null
    }
    phase = Phase.FINISHING
    try {
      session?.stop()
      val ready = withTimeoutOrNull(8.seconds) { finalized.await() } ?: false
      if (!ready || Phase.FINISHING != phase) {
        return null
      }
      val bytes = withContext(Dispatchers.IO) { output.read() }
      return if (Phase.FINISHING == phase && foreground()) { bytes } else { null }
    } catch (x: Throwable) {
      if (x !is Exception || x is CancellationException) {
        throw x
      }
      return null
    } finally {
      cancel()
    }
  }

  private fun unbind() {
    torchOn = false
    camera = null
    if (null != stream || null != video) {
      provider?.unbind(stream, video)
    }
  }

  private fun releaseCamera() {
    try {
      unbind()
    } finally {
      stream?.setSurfaceProvider(null)
      stream = null
      video = null
      provider = null
    }
  }

  @MainThread
  fun cancel() {
    if (Phase.CLOSED == phase) {
      return
    }
    phase = Phase.CLOSED
    host.lifecycle.removeObserver(this)
    started.complete(false)
    finalized.complete(false)
    try {
      session?.stop()
    } finally {
      session = null
      try {
        releaseCamera()
      } finally {
        output.discard()
      }
    }
  }

  override fun onStop(owner: LifecycleOwner) = cancel()

  override fun onDestroy(owner: LifecycleOwner) = cancel()
}
