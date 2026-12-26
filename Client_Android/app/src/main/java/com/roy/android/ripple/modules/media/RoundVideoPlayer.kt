package com.roy.android.ripple.modules.media

import android.content.Context
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.Toast
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Suppress("DEPRECATION")
internal class RoundVideoPlayer(
  private val context: Context,
  private val onFirstFrame: () -> Unit,
  private val dismiss: () -> Unit
) : TextureView.SurfaceTextureListener {
  private val scope = MainScope()
  private val audio = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (0 > change && null != player) {
      dismiss()
    }
  }
  private val texture = TextureView(context).apply {
    this.surfaceTextureListener = this@RoundVideoPlayer
    this.isOpaque = false
  }
  val circle = VideoCircle(context).apply {
    this.isVisible = false
    this.addView(texture, MATCH_PARENT, MATCH_PARENT)
  }
  private var player: MediaPlayer? = null
  private var surface: Surface? = null
  private var pending: ByteArray? = null
  private var progress: Job? = null

  fun open(data: ByteArray) {
    hide()
    circle.let {
      it.progress = 0f
      it.isVisible = true
    }
    pending = data
    texture.surfaceTexture?.let(::prepare)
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
            dismiss()
          }
        }
        setOnInfoListener { source, event, _ ->
          if (player === source && MediaPlayer.MEDIA_INFO_VIDEO_RENDERING_START == event) {
            onFirstFrame()
          }
          false
        }
        setOnErrorListener { source, _, _ ->
          if (player === source) {
            failed()
          }
          true
        }
        setOnPreparedListener { source ->
          if (player === source && circle.isAttachedToWindow && circle.isShown) {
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
      circle.keepScreenOn = true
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
    dismiss()
    Toast.makeText(context, R.string.video_failed, Toast.LENGTH_SHORT).show()
  }

  fun hide() {
    progress?.cancel()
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
    circle.let {
      it.keepScreenOn = false
      it.isVisible = false
    }
  }

  override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) = prepare(surface)

  override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {
    player?.takeIf { null != progress }?.let(::crop)
  }

  override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
    if (null != player || null != pending) {
      dismiss()
    }
    return true
  }

  override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}

  fun close() {
    hide()
    texture.surfaceTextureListener = null
    scope.cancel()
  }
}
