package com.roy.android.ripple.modules.chat

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.text.format.DateUtils
import android.widget.TextView
import com.roy.android.ripple.R
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

internal fun audioTime(durationMs: Long): String = DateUtils.formatElapsedTime(maxOf(1L, durationMs / 1000L))

@Suppress("DEPRECATION")
internal class ChatPlayback(context: Context) {
  private val scope = MainScope()
  private val audio = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private var target: TextView? = null
  private var idle: CharSequence = ""
  private var load: Job? = null
  private var player: MediaPlayer? = null
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (0 > change) {
      stop()
    }
  }

  fun toggle(label: TextView, durationMs: Long, data: suspend () -> ByteArray?) {
    val same = target === label
    stop()
    if (same) {
      return
    }
    target = label
    idle = label.context.getString(R.string.media_play, audioTime(durationMs))
    label.setText(R.string.media_loading)
    load = scope.launch {
      try {
        val source = AttachmentSource(requireNotNull(data()))
        currentCoroutineContext().ensureActive()
        val active = MediaPlayer()
        player = active
        active.run {
          setAudioAttributes(AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build())
          setDataSource(source)
          setOnCompletionListener {
            if (player === it) {
              this@ChatPlayback.stop()
            }
          }
          setOnErrorListener { failed, _, _ ->
            if (player === failed) {
              stop(true)
            }
            true
          }
          setOnPreparedListener { ready ->
            if (player === ready && label.isAttachedToWindow) {
              try {
                check(AudioManager.AUDIOFOCUS_REQUEST_GRANTED == audio.requestAudioFocus(
                  focus, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
                ))
                ready.start()
                label.text = label.context.getString(R.string.media_stop, audioTime(durationMs))
              } catch (x: Throwable) {
                stop(true)
              }
            } else if (player === ready) {
              this@ChatPlayback.stop()
            }
          }
          prepareAsync()
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        stop(true)
      }
    }
  }

  fun unbind(label: TextView) {
    if (target === label) {
      stop()
    }
  }

  fun stop(failed: Boolean = false) {
    load?.cancel()
    load = null
    val previous = player
    player = null
    previous?.release()
    if (null != previous) {
      audio.abandonAudioFocus(focus)
    }
    target?.let {
      it.text = if (failed) { it.context.getString(R.string.media_retry) } else { idle }
    }
    target = null
  }

  fun close() {
    stop()
    scope.cancel()
  }
}
