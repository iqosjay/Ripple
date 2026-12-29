package com.roy.android.ripple.modules.media

import android.content.Context
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.os.Build
import android.view.Surface
import android.view.TextureView
import androidx.core.view.isVisible
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Suppress("DEPRECATION")
internal class VideoPlayer(
  context: Context,
  private val onFirstFrame: () -> Unit,
  private val onFailure: () -> Unit
) : TextureView.SurfaceTextureListener {
  private val scope = MainScope()
  private val audio = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private var focused = false
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (0 > change && focused) {
      changeState { pause() }
    }
  }
  val texture = TextureView(context).apply {
    this.surfaceTextureListener = this@VideoPlayer
    this.isOpaque = false
    this.isVisible = false
  }
  private val chrome = VideoControls(context, ::togglePlayback, ::startDrag, ::seek)
  val controls get() = chrome.root
  private var player: MediaPlayer? = null
  private var surface: Surface? = null
  private var pending: ByteArray? = null
  private var progress: Job? = null
  private var timeline: VideoTimeline? = null
  private var showWhenReady = false

  fun toggleControls() {
    if (null == timeline) {
      showWhenReady = !showWhenReady
    } else {
      chrome.toggle()
    }
  }

  fun open(data: ByteArray) {
    pending = data
    texture.isVisible = true
    texture.surfaceTexture?.let(::prepare)
  }

  // Surface availability and verified bytes can arrive in either order.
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
            changeState { complete() }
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
            onFailure()
          }
          true
        }
        setOnSeekCompleteListener {
          if (player === it) {
            changeState { seekComplete()?.let(::seekToPosition) }
          }
        }
        setOnPreparedListener { source ->
          if (player === source && texture.isAttachedToWindow && texture.isShown) {
            ready(source)
          }
        }
        prepareAsync()
      }
    } catch (x: Throwable) {
      onFailure()
    }
  }

  private fun ready(source: MediaPlayer) {
    try {
      fit(source)
      val state = VideoTimeline(source.duration.coerceAtLeast(1))
      timeline = state
      chrome.prepare(state)
      if (showWhenReady) {
        chrome.toggle()
      }
      update(source, state)
    } catch (x: Throwable) {
      onFailure()
    }
  }

  private fun togglePlayback() = changeState { toggle()?.let(::seekToPosition) }

  private fun startDrag() = changeState { this.startDrag() }

  private fun seek(position: Int) = changeState { this.seek(position)?.let(::seekToPosition) }

  private fun seekToPosition(position: Int) {
    val source = player ?: return
    if (source.isPlaying) {
      source.pause()
    }
    chrome.position(position)
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      source.seekTo(position.toLong(), MediaPlayer.SEEK_CLOSEST)
    } else {
      source.seekTo(position)
    }
  }

  private inline fun changeState(change: VideoTimeline.() -> Unit) {
    val source = player ?: return
    val state = timeline ?: return
    try {
      state.change()
      update(source, state)
    } catch (x: Throwable) {
      onFailure()
    }
  }

  private fun update(source: MediaPlayer, state: VideoTimeline) {
    progress?.cancel()
    progress = null
    if (state.shouldPlay && !focused) {
      focused = AudioManager.AUDIOFOCUS_REQUEST_GRANTED == audio.requestAudioFocus(
        focus, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
      )
      if (!focused) {
        state.pause()
      }
    }
    if (state.shouldPlay) {
      source.start()
      progress = scope.launch {
        while (source === player && state.shouldPlay) {
          try {
            chrome.position(source.currentPosition)
          } catch (x: Throwable) {
            onFailure()
            return@launch
          }
          delay(100.milliseconds)
        }
      }
    } else {
      if (source.isPlaying) {
        source.pause()
      }
      if (!state.playing) {
        abandonFocus()
      }
      if (!state.busy) {
        chrome.position(if (state.finished) { state.duration } else { source.currentPosition })
      }
    }
    texture.keepScreenOn = state.shouldPlay
    chrome.update(state)
  }

  private fun fit(source: MediaPlayer) {
    val width = texture.width
    val height = texture.height
    if (0 >= width || 0 >= height || 0 >= source.videoWidth || 0 >= source.videoHeight) {
      return
    }
    val size = videoSize(source.videoWidth, source.videoHeight, width, height)
    texture.setTransform(Matrix().apply {
      this.setScale(size.width.toFloat() / width, size.height.toFloat() / height, width / 2f, height / 2f)
    })
  }

  private fun abandonFocus() {
    if (focused) {
      focused = false
      audio.abandonAudioFocus(focus)
    }
  }

  fun hide() {
    progress?.cancel()
    progress = null
    pending = null
    timeline = null
    showWhenReady = false
    chrome.reset()
    val previous = player
    player = null
    previous?.release()
    surface?.release()
    surface = null
    abandonFocus()
    texture.let {
      it.keepScreenOn = false
      it.isVisible = false
    }
  }

  override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) = prepare(surface)

  override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {
    if (null != timeline) {
      player?.let(::fit)
    }
  }

  override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
    if (null != player) {
      onFailure()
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
