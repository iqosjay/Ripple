package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ProgressBar
import android.widget.Toast
import androidx.core.graphics.ColorUtils
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.milliseconds

@Suppress("DEPRECATION")
internal class RoundVideoPlayer(private val context: Context) : TextureView.SurfaceTextureListener {
  private val scope = MainScope()
  private val audio = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (0 > change) {
      hide()
    }
  }
  private val texture = TextureView(context).apply {
    this.surfaceTextureListener = this@RoundVideoPlayer
    this.isOpaque = false
  }
  private val circle = VideoCircle(context).apply {
    this.addView(texture, MATCH_PARENT, MATCH_PARENT)
  }
  private val spinner = ProgressBar(context)
  val root = FrameLayout(context).apply {
    this.isVisible = false
    this.contentDescription = context.getString(R.string.video_close)
    this.setOnClickListener { hide() }
    this.setBackgroundColor(ColorUtils.setAlphaComponent(context.palette().background, 230))
    val margin = context.dp(8)
    this.addView(circle, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER).apply {
      this.setMargins(margin, margin, margin, margin)
    })
    this.addView(spinner, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
  }
  private var player: MediaPlayer? = null
  private var surface: Surface? = null
  private var pending: ByteArray? = null
  private var load: Job? = null
  private var progress: Job? = null

  fun open(bytes: suspend () -> ByteArray?) {
    hide()
    root.isVisible = true
    spinner.isVisible = true
    circle.progress = 0f
    texture.alpha = 0f
    load = scope.launch {
      try {
        val data = requireNotNull(bytes())
        currentCoroutineContext().ensureActive()
        pending = data
        texture.surfaceTexture?.let(::prepare)
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        failed()
      }
    }
  }

  // Surface availability and verified network bytes can arrive in either order.
  private fun prepare(target: SurfaceTexture) {
    val bytes = pending ?: return
    pending = null
    try {
      val output = Surface(target)
      surface = output
      val active = MediaPlayer()
      player = active
      active.run {
        setSurface(output)
        setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
        setDataSource(AttachmentSource(bytes))
        setOnCompletionListener {
          if (player === it) {
            hide()
          }
        }
        setOnErrorListener { source, _, _ ->
          if (player === source) {
            failed()
          }
          true
        }
        setOnPreparedListener { source ->
          if (player === source && root.isAttachedToWindow && root.isShown) {
            play(source)
          }
        }
        prepareAsync()
      }
    } catch (x: Throwable) {
      failed()
    }
  }

  private fun play(source: MediaPlayer) {
    try {
      crop(source)
      check(AudioManager.AUDIOFOCUS_REQUEST_GRANTED == audio.requestAudioFocus(
        focus, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
      ))
      source.start()
      texture.alpha = 1f
      spinner.isVisible = false
      root.keepScreenOn = true
      progress = scope.launch {
        val duration = source.duration.coerceAtLeast(1)
        while (player === source) {
          circle.progress = source.currentPosition.toFloat() / duration
          delay(80.milliseconds)
        }
      }
    } catch (x: Throwable) {
      failed()
    }
  }

  private fun crop(source: MediaPlayer) {
    val aspect = source.videoWidth.coerceAtLeast(1).toFloat() / source.videoHeight.coerceAtLeast(1)
    texture.setTransform(Matrix().apply {
      this.setScale(maxOf(1f, aspect), maxOf(1f, 1f / aspect), texture.width / 2f, texture.height / 2f)
    })
  }

  private fun failed() {
    hide()
    Toast.makeText(context, R.string.video_failed, Toast.LENGTH_SHORT).show()
  }

  fun hide() {
    load?.cancel()
    progress?.cancel()
    load = null
    progress = null
    pending = null
    val previous = player
    player = null
    previous?.release()
    surface?.release()
    surface = null
    if (null != previous) {
      audio.abandonAudioFocus(focus)
    }
    root.let {
      it.keepScreenOn = false
      it.isVisible = false
    }
  }

  override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) = prepare(surface)

  override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {
    player?.takeIf { !spinner.isVisible }?.let(::crop)
  }

  override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
    hide()
    return true
  }

  override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}

  fun close() {
    hide()
    texture.surfaceTextureListener = null
    scope.cancel()
  }
}
