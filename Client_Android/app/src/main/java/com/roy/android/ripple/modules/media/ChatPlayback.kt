package com.roy.android.ripple.modules.media

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.os.Build
import android.text.format.DateUtils
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.view.isVisible
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.message.ChatBubble
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

internal fun audioTime(durationMs: Long): String = DateUtils.formatElapsedTime(maxOf(1L, durationMs / 1000L))

@Suppress("DEPRECATION")
internal class ChatPlayback(context: Context) {
  private val scope = MainScope()
  private val audio = context.applicationContext.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private var target: TextView? = null
  private var idle: CharSequence = ""
  private var description: CharSequence? = null
  private var control: VoicePlaybackDrawable? = null
  private var load: Job? = null
  private var loadingHint: Job? = null
  private var player: MediaPlayer? = null
  private var ticker: Job? = null
  private var timeline: SeekBar? = null
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (0 > change) {
      stop()
    }
  }

  fun toggle(label: TextView, durationMs: Long, bubble: ChatBubble? = null, data: suspend () -> ByteArray?) {
    val same = target === label
    stop()
    if (same) {
      return
    }
    target = label
    description = label.contentDescription
    val duration = audioTime(durationMs)
    idle = if (null != bubble) { duration } else { label.context.getString(R.string.media_play, duration) }
    loadingHint = scope.launch {
      delay(140L)
      if (target === label) {
        label.setText(R.string.media_loading)
      }
    }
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
                loadingHint?.cancel()
                loadingHint = null
                ready.start()
                if (null != bubble) {
                  control = bubble.voiceIcon
                  control?.playing(true, true)
                  showProgress(ready, label, bubble.playbackBar(), durationMs)
                } else {
                  label.text = label.context.getString(R.string.media_stop, audioTime(durationMs))
                }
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

  private fun showProgress(active: MediaPlayer, label: TextView, bar: SeekBar, durationMs: Long) {
    val length = active.duration.takeIf { 0 < it } ?: durationMs.coerceIn(1L, Int.MAX_VALUE.toLong()).toInt()
    var tracking = false
    var seeking = false
    var shownSecond = -1L
    fun display(position: Int) {
      val seconds = position / 1000L
      if (seconds != shownSecond) {
        shownSecond = seconds
        val elapsed = DateUtils.formatElapsedTime(seconds)
        label.let {
          it.text = elapsed
          it.contentDescription = it.context.getString(R.string.voice_stop, elapsed)
        }
      }
    }

    fun seek(position: Int) {
      if (player !== active) {
        return
      }
      if (length <= position) {
        stop()
        return
      }
      try {
        seeking = true
        if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
          active.seekTo(position.toLong(), MediaPlayer.SEEK_CLOSEST)
        } else {
          active.seekTo(position)
        }
      } catch (x: Throwable) {
        stop(true)
      }
    }

    active.setOnSeekCompleteListener {
      if (player === active) {
        seeking = false
        if (!tracking) {
          try {
            active.start()
          } catch (x: Throwable) {
            stop(true)
          }
        }
      }
    }
    timeline = bar
    bar.run {
      max = length
      progress = 0
      isVisible = true
      setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
        override fun onStartTrackingTouch(seekBar: SeekBar) {
          if (player === active) {
            try {
              tracking = true
              active.pause()
            } catch (x: Throwable) {
              stop(true)
            }
          }
        }

        override fun onProgressChanged(seekBar: SeekBar, position: Int, fromUser: Boolean) {
          if (fromUser && player === active) {
            display(position)
            // Keyboard and accessibility changes have no touch start or stop event.
            if (!tracking) {
              seek(position)
            }
          }
        }

        override fun onStopTrackingTouch(seekBar: SeekBar) {
          tracking = false
          seek(seekBar.progress)
        }
      })
    }
    display(0)
    ticker = scope.launch {
      while (player === active) {
        if (!tracking && !seeking) {
          val position = try {
            active.currentPosition.coerceIn(0, length)
          } catch (x: Throwable) {
            stop(true)
            break
          }
          bar.progress = position
          display(position)
        }
        delay(80L)
      }
    }
  }

  fun unbind(label: TextView) {
    if (target === label) {
      stop()
    }
  }

  fun stop(failed: Boolean = false) {
    loadingHint?.cancel()
    loadingHint = null
    load?.cancel()
    load = null
    ticker?.cancel()
    ticker = null
    timeline?.let {
      it.setOnSeekBarChangeListener(null)
      it.isVisible = false
      it.progress = 0
    }
    timeline = null
    val previous = player
    player = null
    previous?.release()
    if (null != previous) {
      audio.abandonAudioFocus(focus)
    }
    target?.let {
      control?.playing(false, it.isAttachedToWindow)
      it.text = if (failed) { it.context.getString(R.string.media_retry) } else { idle }
      it.contentDescription = description
    }
    control = null
    description = null
    target = null
  }

  fun close() {
    stop()
    scope.cancel()
  }
}
