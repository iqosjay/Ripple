package com.roy.android.ripple.modules.call

import android.content.Context
import android.media.AudioAttributes
import android.media.Ringtone
import android.media.RingtoneManager
import android.os.Build
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import androidx.annotation.MainThread
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// The call outlives its dialog during rotation. Never keep an Activity or change the user's audio policy.
internal class IncomingCallAlert(context: Context, scope: CoroutineScope) {
  private val application = context.applicationContext
  private var vibrator: Vibrator? = null
  private var ringtone: Ringtone? = null
  private val job = scope.launch(Dispatchers.Main.immediate) {
    try {
      vibrator = runCatching { vibrate() }.getOrNull()
      // A content provider may need to open a custom ringtone. Never block the answer gesture on it.
      val tone = withContext(Dispatchers.IO) {
        runCatching {
          RingtoneManager.getRingtone(application, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE))
        }.getOrNull()
      }
      if (isActive && null != tone) {
        ringtone = tone
        runCatching {
          if (Build.VERSION_CODES.P <= Build.VERSION.SDK_INT) {
            tone.isLooping = true
          }
          tone.play()
          // Older Android versions have no public Ringtone.setLooping().
          while (Build.VERSION_CODES.P > Build.VERSION.SDK_INT && isActive) {
            delay(1_200L)
            if (!tone.isPlaying) {
              tone.play()
            }
          }
        }
      }
      awaitCancellation()
    } finally {
      silence()
    }
  }

  @Suppress("DEPRECATION")
  private fun vibrate(): Vibrator? {
    val device = if (Build.VERSION_CODES.S <= Build.VERSION.SDK_INT) {
      application.getSystemService(VibratorManager::class.java)?.defaultVibrator
    } else {
      application.getSystemService(Vibrator::class.java)
    } ?: return null
    if (!device.hasVibrator()) {
      return null
    }
    val pattern = longArrayOf(0, 360, 160, 360, 1_520)
    if (Build.VERSION_CODES.TIRAMISU <= Build.VERSION.SDK_INT) {
      device.vibrate(VibrationEffect.createWaveform(pattern, 0), VibrationAttributes.createForUsage(VibrationAttributes.USAGE_RINGTONE))
    } else {
      val attributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build()
      if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
        device.vibrate(VibrationEffect.createWaveform(pattern, 0), attributes)
      } else {
        device.vibrate(pattern, 0, attributes)
      }
    }
    return device
  }

  @MainThread
  fun stop() {
    job.cancel()
    // A slow ringtone lookup may still be in progress when the call ends.
    silence()
  }

  private fun silence() {
    vibrator?.let { runCatching { it.cancel() } }
    vibrator = null
    ringtone?.let { runCatching { it.stop() } }
    ringtone = null
  }
}
