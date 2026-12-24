package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.connection.Endpoint
import java.nio.ByteBuffer
import javax.crypto.SecretKey

internal class PendingDelete(val id: Long, operation: ByteArray, val forEveryone: Boolean) {
  private val token = operation.copyOf()
  val operation get() = token.copyOf()

  init {
    require(0 < id && 16 == token.size && 0x40 == (token[6].toInt() and 0xf0) && 0x80 == (token[8].toInt() and 0xc0))
  }
}

internal data class HistoryRow(val message: ChatMessage, val pending: PendingDelete? = null)

internal data class HistoryCheckpoint(val sequence: Long, val count: Int, val lastId: Long) {
  init {
    require(0 <= count && count <= sequence && count <= lastId)
  }
}

// Row zero authenticates the committed cursor. Positive rows hold messages in the single private chat.
internal class HistoryRecords(key: SecretKey, private val account: Int, endpoint: Endpoint) {
  private companion object {
    const val HEADER_SIZE = 8 + 4 + 1
    const val MEDIA_SIZE = 4 + 4 + 8 + 8 + 16 + 32
    const val PENDING_SIZE = 1 + 16
    const val CHECKPOINT_SIZE = 8 + 4 + 8
    // Old rows used at most 32 bytes of MIME text, so both high bits were zero.
    const val READ = 0x80
    const val PENDING = 0x40
    const val MIME_LENGTH = 0x3f
  }

  private val cipher = StorageCipher(key, "ripple.chat.v1", account, endpoint)

  fun checkpoint(state: HistoryCheckpoint): ByteArray {
    val bytes = ByteBuffer.allocate(CHECKPOINT_SIZE).putLong(state.sequence).putInt(state.count).putLong(state.lastId)
    return cipher.seal(bytes.array(), 0)
  }

  fun state(sealed: ByteArray): HistoryCheckpoint {
    val bytes = ByteBuffer.wrap(cipher.open(sealed, 0))
    if (Long.SIZE_BYTES == bytes.remaining()) {
      // Prior to mixed events every sequence had exactly one identically numbered message.
      val sequence = bytes.long
      require(sequence in 0L..Int.MAX_VALUE.toLong())
      return HistoryCheckpoint(sequence, sequence.toInt(), sequence)
    }
    require(CHECKPOINT_SIZE == bytes.remaining())
    return HistoryCheckpoint(bytes.long, bytes.int, bytes.long)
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

  fun seal(row: HistoryRow): ByteArray {
    val message = row.message
    validate(message)
    val mime = message.mimeType.toByteArray()
    val content = if (mime.isEmpty()) { message.text.toByteArray() } else { mime }
    val size = HEADER_SIZE + content.size + (if (mime.isEmpty()) { 0 } else { MEDIA_SIZE }) + (if (null == row.pending) { 0 } else { PENDING_SIZE })
    val flags = mime.size or (if (message.isRead) { READ } else { 0 }) or (if (null != row.pending) { PENDING } else { 0 })
    val buffer = ByteBuffer.allocate(size).putLong(message.time).putInt(message.sender).put(flags.toByte())
    try {
      row.pending?.let {
        require(message.id == it.id && (!it.forEveryone || account == message.sender))
        buffer.put(if (it.forEveryone) { 1.toByte() } else { 0.toByte() }).put(it.operation)
      }
      buffer.put(content)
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

  fun open(id: Long, sealed: ByteArray): HistoryRow {
    require(0 < id)
    val plain = cipher.open(sealed, id)
    try {
      require(HEADER_SIZE < plain.size)
      val buffer = ByteBuffer.wrap(plain)
      val time = buffer.long
      val sender = buffer.int
      val flags = buffer.get().toInt()
      val mimeSize = flags and MIME_LENGTH
      val read = 0 != (flags and READ)
      val pending = if (0 != (flags and PENDING)) {
        require(PENDING_SIZE < buffer.remaining())
        val scope = buffer.get().toInt()
        require(0 == scope || (1 == scope && account == sender))
        PendingDelete(id, ByteArray(16).also { buffer.get(it) }, 1 == scope)
      } else {
        null
      }
      val result = if (0 == mimeSize) {
        val text = ByteArray(buffer.remaining()).also { buffer.get(it) }
        ChatMessage(id, time, sender, text, null, 0, 0, 0, 0, null, null, read).also { text.fill(0) }
      } else {
        require(mimeSize in 1..32 && MEDIA_SIZE + mimeSize == buffer.remaining())
        ChatMessage(
          id, time, sender, null, ByteArray(mimeSize).also { buffer.get(it) },
          buffer.int, buffer.int, buffer.long, buffer.long,
          ByteArray(16).also { buffer.get(it) }, ByteArray(32).also { buffer.get(it) }, read
        )
      }
      validate(result)
      return HistoryRow(result, pending)
    } finally {
      plain.fill(0)
    }
  }
}
