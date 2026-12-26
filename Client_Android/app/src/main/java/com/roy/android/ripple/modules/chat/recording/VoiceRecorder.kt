package com.roy.android.ripple.modules.chat.recording

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaMetadataRetriever
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.annotation.WorkerThread
import com.roy.android.ripple.core.RippleClient
import java.io.File
import java.io.RandomAccessFile
import java.util.concurrent.atomic.AtomicReference
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.time.Duration.Companion.minutes
import kotlinx.coroutines.Dispatchers

internal class VoiceRecorder(
  context: Context,
  private val onLimit: () -> Unit,
  private val onError: () -> Unit
) {
  private class Capture {
    var recorder: MediaRecorder? = null
    var output: RandomAccessFile? = null
    @Volatile var started = false
    @Volatile var limited = false

    fun releaseRecorder() {
      val source = recorder ?: return
      recorder = null
      try {
        source.setOnInfoListener(null)
        source.setOnErrorListener(null)
      } finally {
        source.release()
      }
    }

    fun discard() {
      try {
        releaseRecorder()
      } catch (x: Throwable) {
        // A failed recorder can already have lost its media service.
      } finally {
        try {
          output?.close()
        } catch (x: Throwable) {
          // The temporary file has already been unlinked.
        }
        output = null
      }
    }
  }

  private val application = context.applicationContext
  private val main = Handler(Looper.getMainLooper())
  private val active = AtomicReference<Capture?>()

  val recording: Boolean
    get() = active.get()?.started ?: false

  @Suppress("DEPRECATION")
  private fun newRecorder(): MediaRecorder {
    if (Build.VERSION_CODES.S <= Build.VERSION.SDK_INT) {
      return MediaRecorder(application)
    }
    return MediaRecorder()
  }

  @WorkerThread
  fun start(): Boolean {
    val capture = Capture()
    if (!active.compareAndSet(null, capture)) {
      return false
    }
    synchronized(capture) {
      var success = false
      try {
        if (active.get() !== capture || PackageManager.PERMISSION_GRANTED != application.checkSelfPermission(Manifest.permission.RECORD_AUDIO)) {
          return false
        }
        // Keep only a seekable descriptor. A cancelled or killed process leaves no named audio file behind.
        val file = File.createTempFile("voice-", ".m4a", application.cacheDir)
        try {
          capture.output = RandomAccessFile(file, "rw")
        } finally {
          check(file.delete())
        }
        val source = newRecorder()
        capture.recorder = source
        source.run {
          setAudioSource(MediaRecorder.AudioSource.MIC)
          setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
          setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
          setAudioChannels(1)
          setAudioSamplingRate(44100)
          setAudioEncodingBitRate(96000)
          setMaxDuration(5.minutes.inWholeMilliseconds.toInt())
          setMaxFileSize(RippleClient.MAX_MEDIA_BYTES.toLong())
          setOutputFile(checkNotNull(capture.output).fd)
          setOnInfoListener { _, what, _ ->
            if (MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED == what || MediaRecorder.MEDIA_RECORDER_INFO_MAX_FILESIZE_REACHED == what) {
              main.post {
                if (active.get() === capture && !capture.limited) {
                  capture.limited = true
                  onLimit()
                }
              }
            }
          }
          setOnErrorListener { _, _, _ ->
            main.post {
              if (active.compareAndSet(capture, null)) {
                discardAsync(capture)
                onError()
              }
            }
          }
          prepare()
          if (active.get() !== capture) {
            return false
          }
          this.start()
        }
        capture.started = true
        success = active.get() === capture
        return success
      } catch (x: Throwable) {
        return false
      } finally {
        if (!success) {
          active.compareAndSet(capture, null)
          capture.discard()
        }
      }
    }
  }

  @WorkerThread
  fun amplitude(): Float {
    val capture = active.get() ?: return 0f
    synchronized(capture) {
      if (!capture.started || capture !== active.get()) {
        return 0f
      }
      return try {
        val peak = capture.recorder?.maxAmplitude ?: 0
        kotlin.math.sqrt((peak / 32767f).coerceIn(0f, 1f))
      } catch (x: Throwable) {
        // Metering may race a device-initiated stop at the duration limit.
        0f
      }
    }
  }

  @WorkerThread
  fun finish(): ByteArray? {
    val capture = active.getAndSet(null) ?: return null
    synchronized(capture) {
      try {
        val source = capture.recorder ?: return null
        val output = capture.output ?: return null
        try {
          source.stop()
        } catch (x: Throwable) {
          // Android may already have stopped asynchronously at a configured limit.
          if (!capture.limited) {
            return null
          }
        }
        capture.releaseRecorder()
        val length = output.length()
        if (0L >= length || RippleClient.MAX_MEDIA_BYTES < length) {
          return null
        }
        val metadata = MediaMetadataRetriever()
        try {
          metadata.setDataSource(output.fd)
          val duration = metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: return null
          if (0L >= duration || "yes" != metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO)) {
            return null
          }
        } finally {
          metadata.release()
        }
        output.seek(0)
        return ByteArray(length.toInt()).also { output.readFully(it) }
      } catch (x: Throwable) {
        return null
      } finally {
        capture.discard()
      }
    }
  }

  fun cancel() {
    val capture = active.getAndSet(null) ?: return
    discardAsync(capture)
  }

  private fun discardAsync(capture: Capture) {
    // Invalidate the UI callbacks immediately, then wait for any in-flight prepare off the main thread.
    Dispatchers.IO.dispatch(EmptyCoroutineContext) {
      synchronized(capture) {
        capture.discard()
      }
    }
  }
}
