package com.roy.android.ripple.modules.media

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.media.ExifInterface
import android.media.MediaDataSource
import android.media.MediaMetadataRetriever
import android.net.Uri
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import java.io.ByteArrayOutputStream
import java.io.IOException

internal class MediaTooLarge : IOException()

// Only application-owned bytes reach a player. Never accept a URL from a remote message.
internal class AttachmentSource(private val data: ByteArray) : MediaDataSource() {
  override fun getSize() = data.size.toLong()

  override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
    if (0L > position || position >= data.size) {
      return -1
    }
    val start = position.toInt()
    val length = minOf(size, data.size - start)
    data.copyInto(buffer, offset, start, start + length)
    return length
  }

  override fun close() {}
}

internal class ChatAttachment private constructor(
  val data: ByteArray,
  val mimeType: String,
  val width: Int = 0,
  val height: Int = 0,
  val durationMs: Long = 0,
  val preview: Bitmap? = null
) {
  companion object {
    fun readImage(resolver: ContentResolver, uri: Uri): ChatAttachment = photo(readSource(resolver, uri), false)

    fun readAvatar(resolver: ContentResolver, uri: Uri): ChatAttachment = photo(readSource(resolver, uri), true)

    private fun readSource(resolver: ContentResolver, uri: Uri): ByteArray {
      require(ContentResolver.SCHEME_CONTENT == uri.scheme)
      // Providers may omit or misreport the length. Enforce the limit on the stream too.
      val data = requireNotNull(resolver.openInputStream(uri)).use { input ->
        val bytes = ByteArrayOutputStream()
        val chunk = ByteArray(64 * 1024)
        while (true) {
          val size = input.read(chunk)
          if (0 >= size) {
            break
          }
          if (RippleClient.MAX_MEDIA_BYTES - size < bytes.size()) {
            throw MediaTooLarge()
          }
          bytes.write(chunk, 0, size)
        }
        bytes.toByteArray()
      }
      return data
    }

    // The picker already normalized orientation. Restoring a draft must not recompress its JPEG.
    fun restore(mime: String, data: ByteArray): ChatAttachment {
      require(data.size in 1..RippleClient.MAX_MEDIA_BYTES)
      return when {
        "image/jpeg" == mime      -> {
          val options = BitmapFactory.Options().apply { this.inJustDecodeBounds = true }
          BitmapFactory.decodeByteArray(data, 0, data.size, options)
          require(mime == options.outMimeType && options.outWidth in 1..2048 && options.outHeight in 1..2048)
          ChatAttachment(data, mime, options.outWidth, options.outHeight, preview = decode(data, 256))
        }
        "video/mp4" == mime       -> video(data)
        mime.startsWith("audio/") -> audio(data)
        else                      -> throw IOException()
      }
    }

    fun video(data: ByteArray): ChatAttachment {
      require(data.size in 1..RippleClient.MAX_MEDIA_BYTES)
      return ChatAttachment(data, "video/mp4", preview = videoFrame(data))
    }

    fun videoFrame(data: ByteArray): Bitmap {
      val reader = MediaMetadataRetriever()
      try {
        reader.setDataSource(AttachmentSource(data))
        val width = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: 0
        val height = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: 0
        require(width in 1..4096 && height in 1..4096 && 4194304 >= width * height)
        val frame = requireNotNull(reader.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC))
        return android.media.ThumbnailUtils.extractThumbnail(frame, 384, 384)
      } finally {
        reader.release()
      }
    }

    fun audio(data: ByteArray): ChatAttachment {
      require(data.size in 1..RippleClient.MAX_MEDIA_BYTES)
      val reader = MediaMetadataRetriever()
      try {
        reader.setDataSource(AttachmentSource(data))
        require("yes" == reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO))
        require("yes" != reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO))
        val duration = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
        require(0 < duration)
        val mime = when (val type = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_MIMETYPE)) {
          "audio/mp4", "video/mp4", "audio/x-m4a"           -> "audio/mp4"
          "audio/mp3", "audio/mpeg"                         -> "audio/mpeg"
          "audio/aac", "audio/aac-adts", "audio/x-aac"      -> "audio/aac"
          "audio/vorbis", "audio/ogg", "application/ogg"    -> "audio/ogg"
          "audio/wav", "audio/x-wav", "audio/vnd.wave"      -> "audio/wav"
          "audio/webm", "video/webm", "video/x-matroska"    -> "audio/webm"
          "audio/3gpp", "video/3gpp"                        -> "audio/3gpp"
          "audio/flac", "audio/opus"                        -> type
          else                                              -> throw IOException()
        }
        return ChatAttachment(data, mime, durationMs = duration)
      } finally {
        reader.release()
      }
    }

    // Check decoded dimensions independently of the metadata supplied by the sender.
    fun decode(data: ByteArray, limit: Int, message: ChatMessage? = null): Bitmap {
      val options = BitmapFactory.Options()
      options.run {
        inJustDecodeBounds = true
        BitmapFactory.decodeByteArray(data, 0, data.size, this)
        require(outWidth in 1..32768 && outHeight in 1..32768)
        if (null != message) {
          require("image/jpeg" == outMimeType && outWidth == message.width && outHeight == message.height)
        }
        inSampleSize = 1
        while (limit * inSampleSize < maxOf(outWidth, outHeight)) {
          inSampleSize *= 2
        }
        inJustDecodeBounds = false
      }
      return requireNotNull(BitmapFactory.decodeByteArray(data, 0, data.size, options))
    }

    private fun photo(data: ByteArray, avatar: Boolean): ChatAttachment {
      val source = decode(data, 2048)
      val orientation = try {
        data.inputStream().use { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) }
      } catch (x: Throwable) {
        ExifInterface.ORIENTATION_NORMAL
      }
      val matrix = Matrix().apply {
        when (orientation) {
          ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> this.setScale(-1f, 1f)
          ExifInterface.ORIENTATION_FLIP_VERTICAL   -> this.setScale(1f, -1f)
          ExifInterface.ORIENTATION_ROTATE_180      -> this.setRotate(180f)
          ExifInterface.ORIENTATION_ROTATE_90       -> this.setRotate(90f)
          ExifInterface.ORIENTATION_ROTATE_270      -> this.setRotate(-90f)
          ExifInterface.ORIENTATION_TRANSPOSE       -> {
            this.setRotate(90f)
            this.postScale(-1f, 1f)
          }
          ExifInterface.ORIENTATION_TRANSVERSE      -> {
            this.setRotate(-90f)
            this.postScale(-1f, 1f)
          }
        }
      }
      // Bake in orientation and omit GPS and other original EXIF data.
      val rotated = Bitmap.createBitmap(source, 0, 0, source.width, source.height, matrix, true)
      val bitmap = if (rotated.hasAlpha()) {
        Bitmap.createBitmap(rotated.width, rotated.height, Bitmap.Config.ARGB_8888).also { output ->
          Canvas(output).run {
            drawColor(Color.WHITE)
            drawBitmap(rotated, 0f, 0f, null)
          }
        }
      } else {
        rotated
      }
      val output = if (avatar) {
        val side = minOf(bitmap.width, bitmap.height)
        val square = Bitmap.createBitmap(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side)
        Bitmap.createScaledBitmap(square, 512, 512, true)
      } else {
        bitmap
      }
      val compressed = ByteArrayOutputStream()
      check(output.compress(Bitmap.CompressFormat.JPEG, 88, compressed))
      val limit = if (avatar) { RippleClient.MAX_AVATAR_BYTES } else { RippleClient.MAX_MEDIA_BYTES }
      if (limit < compressed.size()) {
        throw MediaTooLarge()
      }
      val jpeg = compressed.toByteArray()
      return ChatAttachment(jpeg, "image/jpeg", output.width, output.height, preview = decode(jpeg, 256))
    }
  }
}
