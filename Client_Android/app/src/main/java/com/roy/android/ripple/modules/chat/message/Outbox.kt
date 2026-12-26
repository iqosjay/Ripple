package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.media.ChatAttachment
import java.util.UUID

internal enum class SendStatus { SENDING, FAILED, SENT, DELIVERED, READ }

internal class Outgoing(
  val room: Int,
  val operation: ByteArray,
  val media: ChatAttachment?,
  val row: ChatMessage,
  val status: SendStatus = SendStatus.SENDING
) {
  private var retried = false

  fun retryTransportOnce(): Boolean {
    if (retried) {
      return false
    }
    retried = true
    return true
  }

  fun withStatus(next: SendStatus): Outgoing {
    // DiffUtil needs a new immutable row for a state change, but keeps the original item identity.
    val copy = ChatMessage(
      row.id, row.time, row.sender, row.text.toByteArray(), row.mimeType.toByteArray(), row.width, row.height,
      row.durationMs, row.sizeBytes, null, null, false, false, operation
    )
    return Outgoing(room, operation, media, copy, next)
  }
}

// Negative row IDs are local only. The existing client UUID reconciles the server echo, including a lost reply.
internal class Outbox {
  private val items = linkedMapOf<UUID, Outgoing>()
  private var localId = 0L

  fun add(room: Int, sender: Int, text: String = "", media: ChatAttachment? = null): Outgoing {
    require(0 != room && 0 < sender && (null != media || text.isNotBlank()))
    val id = newOperationId()
    val row = ChatMessage(
      --localId, System.currentTimeMillis(), sender, text.toByteArray(), media?.mimeType?.toByteArray(),
      media?.width ?: 0, media?.height ?: 0, media?.durationMs ?: 0L, media?.data?.size?.toLong() ?: 0L,
      null, null, false, false, id
    )
    val item = Outgoing(room, id, media, row)
    items[checkNotNull(row.clientId)] = item
    return item
  }

  fun find(room: Int, row: ChatMessage): Outgoing? {
    if (0L <= row.id) {
      return null
    }
    return items[row.clientId]?.takeIf { it.room == room && it.row.id == row.id }
  }

  fun status(room: Int, row: ChatMessage) = when {
    row.isRead    -> SendStatus.READ
    row.delivered -> SendStatus.DELIVERED
    else          -> find(room, row)?.status ?: SendStatus.SENT
  }

  fun canRetry(room: Int, row: ChatMessage) = SendStatus.FAILED == find(room, row)?.status

  fun retry(room: Int, row: ChatMessage): Outgoing? {
    val previous = find(room, row) ?: return null
    if (SendStatus.FAILED != previous.status || previous.row !== row) {
      return null
    }
    val item = previous.withStatus(SendStatus.SENDING)
    items[checkNotNull(row.clientId)] = item
    return item
  }

  fun complete(item: Outgoing, result: Int) {
    val key = checkNotNull(item.row.clientId)
    if (items[key] === item) {
      items[key] = item.withStatus(if (RippleClient.OK == result) { SendStatus.SENT } else { SendStatus.FAILED })
    }
  }

  fun reconcile(room: Int, confirmed: List<ChatMessage>, onMedia: (ChatMessage, ChatAttachment) -> Unit = { _, _ -> }) {
    if (items.isEmpty()) {
      return
    }
    for (row in confirmed) {
      val item = items[row.clientId] ?: continue
      if (room == item.room && row.sender == item.row.sender && 0L < row.id) {
        items.remove(row.clientId)
        item.media?.let { onMedia(row, it) }
      }
    }
  }

  fun rows(room: Int, confirmed: List<ChatMessage>): List<ChatMessage> {
    if (items.isEmpty()) {
      return confirmed
    }
    val extra = items.values.filter { room == it.room }
    return if (extra.isEmpty()) { confirmed } else { confirmed + extra.map { it.row } }
  }

  fun discardRoom(room: Int) {
    items.entries.removeAll { it.value.room == room }
  }

  fun clear() = items.clear()
}
