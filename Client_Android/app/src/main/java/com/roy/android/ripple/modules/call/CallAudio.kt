package com.roy.android.ripple.modules.call

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.os.Build
import android.os.SystemClock
import androidx.annotation.MainThread
import com.roy.android.ripple.core.RippleCore
import java.util.concurrent.Executor
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.atomic.AtomicBoolean
import org.webrtc.audio.JavaAudioDeviceModule

// Own only our temporary communication route. Leave a connected headset alone on the default route.
@Suppress("DEPRECATION")
internal class CallAudio(private val context: Context, private val fail: () -> Unit) {
  private val manager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val attributes = AudioAttributes.Builder()
    .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
    .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
    .build()
  private val focus = AudioManager.OnAudioFocusChangeListener { change ->
    if (AudioManager.AUDIOFOCUS_LOSS == change || AudioManager.AUDIOFOCUS_LOSS_TRANSIENT == change) {
      fail()
    }
  }
  private val request = if (Build.VERSION.SDK_INT >= 26) {
    AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
      .setAudioAttributes(attributes)
      .setOnAudioFocusChangeListener(focus)
      .build()
  } else {
    null
  }
  private var focused = false
  private var originalMode = AudioManager.MODE_NORMAL
  private var originalSpeaker = false
  private var routed = false

  @MainThread
  fun start(speaker: Boolean) {
    originalMode = manager.mode
    if (Build.VERSION.SDK_INT < 31) {
      originalSpeaker = manager.isSpeakerphoneOn
    }
    val result = if (Build.VERSION.SDK_INT >= 26) {
      manager.requestAudioFocus(requireNotNull(request))
    } else {
      manager.requestAudioFocus(focus, AudioManager.STREAM_VOICE_CALL, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
    }
    check(AudioManager.AUDIOFOCUS_REQUEST_GRANTED == result)
    focused = true
    manager.mode = AudioManager.MODE_IN_COMMUNICATION
    setSpeaker(speaker)
  }

  @MainThread
  fun setSpeaker(speaker: Boolean) {
    if (!focused) {
      return
    }
    if (Build.VERSION.SDK_INT < 31) {
      manager.isSpeakerphoneOn = speaker
    } else if (speaker) {
      val output = manager.availableCommunicationDevices.firstOrNull { AudioDeviceInfo.TYPE_BUILTIN_SPEAKER == it.type }
      routed = null != output && manager.setCommunicationDevice(output)
    } else if (routed) {
      manager.clearCommunicationDevice()
      routed = false
    }
  }

  @MainThread
  fun close() {
    if (!focused) {
      return
    }
    focused = false
    runCatching {
      if (Build.VERSION.SDK_INT < 31) {
        manager.isSpeakerphoneOn = originalSpeaker
      } else if (routed) {
        manager.clearCommunicationDevice()
      }
    }
    runCatching {
      if (AudioManager.MODE_IN_COMMUNICATION == manager.mode) {
        manager.mode = originalMode
      }
    }
    runCatching {
      if (Build.VERSION.SDK_INT >= 26) {
        manager.abandonAudioFocusRequest(requireNotNull(request))
      } else {
        manager.abandonAudioFocus(focus)
      }
    }
  }

  fun createModule(scheduler: ScheduledExecutorService, samples: (JavaAudioDeviceModule.AudioSamples) -> Unit): JavaAudioDeviceModule {
    val errors = object : JavaAudioDeviceModule.AudioRecordErrorCallback, JavaAudioDeviceModule.AudioTrackErrorCallback {
      override fun onWebRtcAudioRecordInitError(error: String) = fail()
      override fun onWebRtcAudioRecordStartError(code: JavaAudioDeviceModule.AudioRecordStartErrorCode, error: String) = fail()
      override fun onWebRtcAudioRecordError(error: String) = fail()
      override fun onWebRtcAudioTrackInitError(error: String) = fail()
      override fun onWebRtcAudioTrackStartError(code: JavaAudioDeviceModule.AudioTrackStartErrorCode, error: String) = fail()
      override fun onWebRtcAudioTrackError(error: String) = fail()
    }
    return JavaAudioDeviceModule.builder(context)
      .setScheduler(scheduler)
      .setAudioAttributes(attributes)
      .setAudioFormat(AudioFormat.ENCODING_PCM_16BIT)
      .setAudioRecordErrorCallback(errors)
      .setAudioTrackErrorCallback(errors)
      .setSamplesReadyCallback { samples(it) }
      .setEnableVolumeLogger(false)
      .createAudioDeviceModule()
  }
}

// WebRTC gives each callback a fresh PCM copy. Never run analysis on its real-time capture thread.
internal class MicrophoneMeter(private val worker: Executor, private val report: (Float) -> Unit) {
  private var next = 0L
  private val pending = AtomicBoolean()
  @Volatile var enabled = true

  fun accept(samples: JavaAudioDeviceModule.AudioSamples) {
    val now = SystemClock.elapsedRealtime()
    if (!enabled || now < next || AudioFormat.ENCODING_PCM_16BIT != samples.audioFormat || !pending.compareAndSet(false, true)) {
      return
    }
    next = now + 100L
    worker.execute {
      try {
        if (enabled) {
          val level = RippleCore.micLevel(samples.data, samples.channelCount)
          if (enabled) {
            report(level.coerceIn(0f, 1f))
          }
        }
      } catch (x: Throwable) {
        // A missing optional meter must not interrupt an active call.
        enabled = false
      } finally {
        samples.data.fill(0)
        pending.set(false)
      }
    }
  }
}
