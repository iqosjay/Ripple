package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.connection.Endpoint
import java.nio.ByteBuffer
import javax.crypto.SecretKey

// Row zero authenticates the committed cursor. Positive rows hold messages in the single private chat.
internal class HistoryRecords(key: SecretKey, account: Int, endpoint: Endpoint) {
  private companion object {
    const val HEADER_SIZE = 8 + 4 + 1
    const val MEDIA_SIZE = 4 + 4 + 8 + 8 + 16 + 32
  }

  private val cipher = StorageCipher(key, "ripple.chat.v1", account, endpoint)

  fun checkpoint(sequence: Long): ByteArray {
    require(0 <= sequence)
    return cipher.seal(ByteBuffer.allocate(Long.SIZE_BYTES).putLong(sequence).array(), 0)
  }

  fun sequence(sealed: ByteArray): Long {
    val bytes = cipher.open(sealed, 0)
    require(Long.SIZE_BYTES == bytes.size)
    return ByteBuffer.wrap(bytes).long.also { require(0 <= it) }
  }

  private fun validate(message: ChatMessage) {
    require(0 < message.id && 0 < message.time && 0 < message.sender)
    if (message.mimeType.isEmpty()) {
      require(MessageText.valid(message.text))
      return
    }
    require(message.text.isEmpty() && 16 == message.idFile.size && 32 == message.sha256.size)
    require(message.sizeBytes in 1L..DemoClient.MAX_MEDIA_BYTES.toLong())
    require(32 >= message.mimeType.toByteArray().size)
    when {
      message.isImage -> require(message.width in 1..4096 && message.height in 1..4096 && 0L == message.durationMs)
      message.isVideo -> require(0 == message.width && 0 == message.height && 0L == message.durationMs)
      message.isAudio -> require(0 == message.width && 0 == message.height && 0 < message.durationMs)
      else            -> throw IllegalArgumentException()
    }
  }

  fun seal(message: ChatMessage): ByteArray {
    validate(message)
    val mime = message.mimeType.toByteArray()
    val content = if (mime.isEmpty()) { message.text.toByteArray() } else { mime }
    val size = HEADER_SIZE + content.size + if (mime.isEmpty()) { 0 } else { MEDIA_SIZE }
    val buffer = ByteBuffer.allocate(size).putLong(message.time).putInt(message.sender).put(mime.size.toByte()).put(content)
    try {
      if (mime.isNotEmpty()) {
        buffer.putInt(message.width).putInt(message.height).putLong(message.durationMs).putLong(message.sizeBytes)
        buffer.put(message.idFile).put(message.sha256)
      }
      return cipher.seal(buffer.array(), message.id)
    } finally {
      buffer.array().fill(0)
      content.fill(0)
    }
  }

  fun open(id: Long, sealed: ByteArray): ChatMessage {
    require(0 < id)
    val plain = cipher.open(sealed, id)
    try {
      require(HEADER_SIZE < plain.size)
      val buffer = ByteBuffer.wrap(plain)
      val time = buffer.long
      val sender = buffer.int
      val mimeSize = buffer.get().toInt()
      val result = if (0 == mimeSize) {
        val text = ByteArray(buffer.remaining()).also { buffer.get(it) }
        ChatMessage(id, time, sender, text, null, 0, 0, 0, 0, null, null).also { text.fill(0) }
      } else {
        require(mimeSize in 1..32 && MEDIA_SIZE + mimeSize == buffer.remaining())
        ChatMessage(
          id, time, sender, null, ByteArray(mimeSize).also { buffer.get(it) },
          buffer.int, buffer.int, buffer.long, buffer.long,
          ByteArray(16).also { buffer.get(it) }, ByteArray(32).also { buffer.get(it) }
        )
      }
      validate(result)
      return result
    } finally {
      plain.fill(0)
    }
  }
}
