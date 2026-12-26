package com.roy.android.ripple.modules.chat.recording

import android.content.Context
import android.media.MediaMetadataRetriever
import android.os.Build
import android.os.ParcelFileDescriptor
import androidx.annotation.WorkerThread
import androidx.camera.video.FileDescriptorOutputOptions
import androidx.camera.video.FileOutputOptions
import androidx.camera.video.PendingRecording
import androidx.camera.video.Recorder
import com.roy.android.ripple.core.RippleClient
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.Dispatchers

// This object never owns the preview or the activity. Cleanup can outlive a cancelled camera session.
internal class RoundVideoOutput(private val app: Context) {
  private val duration = 60.seconds.inWholeMilliseconds
  private val maxBytes = RippleClient.MAX_MEDIA_BYTES.toLong()
  private var path: File? = null
  private var descriptor: ParcelFileDescriptor? = null
  private var discarded = false

  @WorkerThread
  @Synchronized
  fun prepare(recorder: Recorder): PendingRecording? {
    if (discarded) {
      return null
    }
    val file = File.createTempFile("round-", ".mp4", app.cacheDir)
    path = file
    if (Build.VERSION_CODES.O <= Build.VERSION.SDK_INT) {
      // CameraX duplicates this descriptor. Unlink now so process death leaves no named video.
      val output = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_WRITE)
      descriptor = output
      check(file.delete())
      path = null
      val options = FileDescriptorOutputOptions.Builder(output)
        .setFileSizeLimit(maxBytes)
        .setDurationLimitMillis(duration)
        .build()
      return recorder.prepareRecording(app, options)
    }
    // MediaMuxer requires a pathname on Android 7.
    val options = FileOutputOptions.Builder(file)
      .setFileSizeLimit(maxBytes)
      .setDurationLimitMillis(duration)
      .build()
    return recorder.prepareRecording(app, options)
  }

  @WorkerThread
  @Synchronized
  fun read(): ByteArray? {
    if (discarded) {
      return null
    }
    val output = descriptor ?: ParcelFileDescriptor.open(checkNotNull(path), ParcelFileDescriptor.MODE_READ_ONLY)
    descriptor = null
    ParcelFileDescriptor.AutoCloseInputStream(output).use { stream ->
      val size = output.statSize
      if (size !in 1L..maxBytes) {
        return null
      }
      val metadata = MediaMetadataRetriever()
      try {
        metadata.run {
          setDataSource(output.fileDescriptor)
          val length = extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: return null
          if (length !in 1L..duration ||
            "video/mp4" != extractMetadata(MediaMetadataRetriever.METADATA_KEY_MIMETYPE) ||
            "yes" != extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO) ||
            "yes" != extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO)
          ) {
            return null
          }
        }
      } finally {
        metadata.release()
      }
      stream.channel.position(0)
      return ByteArray(size.toInt()).also { DataInputStream(stream).readFully(it) }
    }
  }

  fun discard() {
    Dispatchers.IO.dispatch(EmptyCoroutineContext) { close() }
  }

  @Synchronized
  private fun close() {
    discarded = true
    try {
      descriptor?.close()
    } catch (x: Throwable) {
      if (x !is IOException) {
        throw x
      }
    } finally {
      descriptor = null
      // Finalize retries deletion if a cancelled pre-O encoder created the path late.
      path?.delete()
    }
  }
}
