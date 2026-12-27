package com.roy.android.ripple.modules.scan

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.FrameLayout
import androidx.camera.core.Camera
import androidx.camera.core.CameraState
import androidx.camera.core.TorchState
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.isVisible
import androidx.lifecycle.Observer
import com.google.android.material.snackbar.Snackbar
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.cancel
import kotlinx.coroutines.withContext
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

internal interface ScanPermission {
  fun requestCamera()
  fun chooseCode()
}

internal class ScanActivity(override val presenter: ChatPresenter) : BaseActivity<ChatPresenter>() {
  var onScan: ((RippleCode) -> Unit)? = null
  override val route = RippleRoutes.SCAN
  override val titleRes = R.string.qr_scan_title
  private lateinit var preview: PreviewView
  private lateinit var guide: ScannerGuideView
  private var bound: Camera? = null
  private var torch: Camera? = null
  private var switching = false
  private var decoding: Job? = null
  private var selected: Uri? = null
  private var picking = false
  private val torchChanged = Observer<Int> { updateTorch() }
  private val cameraChanged = Observer<CameraState> {
    updateTorch()
    guide.message.setText(if (null == it.error) { R.string.qr_scan_hint } else { R.string.qr_camera_error })
  }
  private val streaming = Observer<PreviewView.StreamState> {
    guide.setStreaming(started && null != analysis && PreviewView.StreamState.STREAMING == it)
  }
  private val scope = MainScope()
  private var started = false
  private var requested = false
  private var opening: Job? = null
  private var provider: ProcessCameraProvider? = null
  private var analysis: ImageAnalysis? = null
  private var stream: Preview? = null

  override fun configureActionbar() {
    super.configureActionbar()
    actionbar.action(R.id.bar_action, R.drawable.ic_scanner_gallery, context.getString(R.string.qr_gallery)) {
      if (started && !picking && null == decoding) {
        picking = true
        releaseCamera()
        (context.themeHost() as ScanPermission).chooseCode()
      }
    }
  }

  override fun createBody(): View {
    preview = PreviewView(context).apply {
      this.implementationMode = PreviewView.ImplementationMode.COMPATIBLE
      this.scaleType = PreviewView.ScaleType.FILL_CENTER
    }
    guide = ScannerGuideView(context).apply {
      this.message.setText(R.string.qr_scan_hint)
      this.light.setOnClickListener { toggleTorch() }
    }
    return FrameLayout(context).apply {
      this.setBackgroundColor(Color.BLACK)
      this.addView(preview, MATCH_PARENT, MATCH_PARENT)
      this.addView(guide, MATCH_PARENT, MATCH_PARENT)
    }
  }

  override fun onStart() {
    started = true
    preview.previewStreamState.observe(context.themeHost(), streaming)
    resumeInput()
  }

  fun receiveImage(uri: Uri?) {
    picking = false
    selected = uri
    releaseCamera()
    resumeInput()
  }

  private fun resumeInput() {
    if (!started || picking || null != decoding) {
      return
    }
    val uri = selected
    if (null == uri) {
      startCamera(!requested)
      return
    }
    actionbar.actionEnabled = false
    val resolver = context.applicationContext.contentResolver
    decoding = scope.launch {
      val values = try {
        withContext(Dispatchers.IO) { QRCodeImageDecoder.decode(resolver, uri) }
      } catch (x: Throwable) {
        if (x is CancellationException || x !is Exception) {
          throw x
        }
        null
      }
      if (!started || selected != uri) {
        return@launch
      }
      selected = null
      decoding = null
      actionbar.actionEnabled = true
      val error = when {
        null == values   -> R.string.qr_read_error
        values.isEmpty() -> R.string.qr_no_code
        1 != values.size -> R.string.qr_ambiguous
        else             -> handle(values.single())
      }
      if (0 != error && started) {
        Snackbar.make(guide, error, Snackbar.LENGTH_SHORT).show()
        startCamera(false)
      }
    }
  }

  private fun updateTorch() {
    val info = torch?.cameraInfo
    val on = TorchState.ON == info?.torchState?.value
    guide.light.let {
      it.isVisible = null != info
      guide.showTorch(on)
      it.isEnabled = !switching && CameraState.Type.OPEN == info?.cameraState?.value?.type
      it.contentDescription = context.getString(if (on) { R.string.qr_torch_off } else { R.string.qr_torch_on })
    }
  }

  private fun toggleTorch() {
    val camera = torch ?: return
    if (switching || !started) {
      return
    }
    switching = true
    updateTorch()
    val result = camera.cameraControl.enableTorch(TorchState.ON != camera.cameraInfo.torchState.value)
    val binding = analysis
    result.addListener({
      if (started && analysis === binding && torch === camera) {
        switching = false
        updateTorch()
        try {
          result.get()
        } catch (x: Throwable) {
          if (x !is Exception) {
            throw x
          }
          Snackbar.make(guide, R.string.qr_torch_error, Snackbar.LENGTH_SHORT).show()
        }
      }
    }, ContextCompat.getMainExecutor(context))
  }

  fun permissionResult() {
    if (started) {
      startCamera(false)
    }
  }

  private fun startCamera(prompt: Boolean) {
    if (!started || picking || null != selected || (opening?.isActive ?: false) || null != analysis) {
      return
    }
    val host = context.themeHost()
    if (PackageManager.PERMISSION_GRANTED != host.checkSelfPermission(Manifest.permission.CAMERA)) {
      guide.message.setText(R.string.qr_permission)
      if (prompt) {
        requested = true
        (host as ScanPermission).requestCamera()
      }
      return
    }
    guide.message.setText(R.string.qr_scan_hint)
    opening = scope.launch {
      try {
        val cameras = withTimeoutOrNull(10.seconds) { ProcessCameraProvider.awaitInstance(context.applicationContext) }
        if (null == cameras || !started || host.isFinishing || host.isDestroyed) {
          failed()
          return@launch
        }
        val selector = if (cameras.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
          CameraSelector.DEFAULT_BACK_CAMERA
        } else {
          CameraSelector.DEFAULT_FRONT_CAMERA
        }
        val feed = Preview.Builder().build()
        feed.setSurfaceProvider(preview.surfaceProvider)
        val reader = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
        provider = cameras
        stream = feed
        analysis = reader
        val decoder = QRDecoder()
        reader.setAnalyzer(Dispatchers.Default.asExecutor()) { image ->
          val value = try {
            val plane = image.planes[0]
            decoder.read(plane.buffer, image.width, image.height, plane.rowStride)
          } finally {
            image.close()
          }
          if (null != value) {
            scope.launch {
              if (started && analysis === reader) {
                val error = handle(value)
                if (0 != error) {
                  guide.message.setText(error)
                }
              }
            }
          }
        }
        val camera = cameras.bindToLifecycle(host, selector, feed, reader)
        if (camera.cameraInfo.hasFlashUnit()) {
          torch = camera
          camera.cameraInfo.torchState.observe(host, torchChanged)
        }
        camera.cameraInfo.cameraState.observe(host, cameraChanged)
        bound = camera
        updateTorch()
      } catch (x: Throwable) {
        if (x !is Exception || x is CancellationException) {
          throw x
        }
        failed()
      }
    }
  }

  private fun failed() {
    releaseCamera()
    guide.message.setText(R.string.qr_camera_error)
  }

  private fun handle(value: String): Int {
    val address = presenter.activeAddress()
    val code = address?.let { RippleCode.parse(value, it) }
    val error = when {
      null == code                                                               -> R.string.qr_invalid
      RippleCode.Kind.USER == code.kind && presenter.userId == code.id           -> R.string.qr_self
      RippleCode.Kind.EMAIL == code.kind && presenter.accountEmail == code.email -> R.string.qr_self
      else                                                                       -> 0
    }
    if (0 == error && presenter.signedIn && null != code && finish()) {
      onScan?.invoke(code)
    }
    return error
  }

  private fun releaseCamera() {
    bound?.cameraInfo?.cameraState?.removeObserver(cameraChanged)
    torch?.let {
      it.cameraInfo.torchState.removeObserver(torchChanged)
      if (switching || TorchState.ON == it.cameraInfo.torchState.value) {
        it.cameraControl.enableTorch(false)
      }
    }
    bound = null
    torch = null
    switching = false
    updateTorch()
    guide.setStreaming(false)
    opening?.cancel()
    opening = null
    analysis?.clearAnalyzer()
    // The camera provider is shared with round video recording.
    provider?.unbind(*listOfNotNull(stream, analysis).toTypedArray())
    analysis = null
    stream = null
    provider = null
  }

  override fun onStop() {
    started = false
    preview.previewStreamState.removeObserver(streaming)
    decoding?.cancel()
    decoding = null
    releaseCamera()
  }

  override fun onDestroy() {
    scope.cancel()
  }
}
