package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.media.ChatAttachment
import java.nio.ByteBuffer
import java.util.UUID

internal enum class SendStatus { SENDING, ACCEPTED, FAILED, SENT, DELIVERED, READ }

internal class Outgoing(
  val room: Int,
  val operation: ByteArray,
  val media: ChatAttachment?,
  val row: ChatMessage,
  val status: SendStatus = SendStatus.SENDING,
  val terminalFailure: Boolean = false
) {
  private var retried = false
  val needsAttachment get() = null == media && row.mimeType.isNotEmpty()

  fun retryTransportOnce(): Boolean {
    if (retried) {
      return false
    }
    retried = true
    return true
  }

  fun withStatus(next: SendStatus, id: ByteArray = operation, terminal: Boolean = false, time: Long = row.time): Outgoing {
    // DiffUtil needs a new immutable row for a state change, but keeps the original item identity.
    val copy = ChatMessage(
      row.id, time, row.sender, row.text.toByteArray(), row.mimeType.toByteArray(), row.width, row.height,
      row.durationMs, row.sizeBytes, null, null, false, false, id
    )
    return Outgoing(room, id, media, copy, next, terminal)
  }
}

// Negative row IDs are local only. The existing client UUID reconciles the server echo, including a lost reply.
internal class Outbox {
  private val items = linkedMapOf<UUID, Outgoing>()
  // An echo can arrive before the terminal result or the commit of its local history page.
  private val observed = mutableSetOf<UUID>()
  private val acknowledgments = linkedMapOf<UUID, ByteArray>()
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
    if (SendStatus.FAILED != previous.status || previous.row !== row || previous.needsAttachment) {
      return null
    }
    // A terminal operation cannot be re-encrypted under its original UUID.
    val id = if (previous.terminalFailure) {
      dismiss(room, row)
      newOperationId()
    } else {
      previous.operation
    }
    val item = previous.withStatus(SendStatus.SENDING, id)
    items[checkNotNull(item.row.clientId)] = item
    return item
  }

  fun dismiss(room: Int, row: ChatMessage): Boolean {
    val item = find(room, row) ?: return false
    if (!item.terminalFailure || item.row !== row) {
      return false
    }
    val key = checkNotNull(row.clientId)
    items.remove(key)
    acknowledgments[key] = item.operation
    return true
  }

  fun complete(item: Outgoing, result: Int, accepted: Boolean = false) {
    val key = checkNotNull(item.row.clientId)
    if (items[key] === item) {
      val next = when {
        RippleClient.PENDING == result -> return
        RippleClient.OK != result      -> SendStatus.FAILED
        accepted                       -> SendStatus.ACCEPTED
        else                           -> SendStatus.SENT
      }
      items[key] = item.withStatus(next)
    }
  }

  // Keep negative row IDs until history actually supplies an echo. A server ID alone is not a row.
  fun restore(records: List<DeliveryReply.Record>, committed: Set<UUID>, removed: (Int, Long) -> Boolean): Boolean {
    var changed = false
    for (record in records) {
      val key = ByteBuffer.wrap(record.operation)
        .let { UUID(it.long, it.long) }
      if (key in acknowledgments) {
        continue
      }
      val existing = items[key]
      val source = record.row
      if (null != existing && (existing.room != record.peer || null != source && existing.row.sender != source.sender)) {
        continue
      }
      if (null == source || removed(record.peer, source.id) || key in committed) {
        acknowledgments[key] = record.operation
        if (null != items.remove(key)) {
          changed = true
        }
        continue
      }
      if (key in observed) {
        continue
      }
      val status = when (record.state) {
        DeliveryReply.SUBMITTED -> SendStatus.SENDING
        DeliveryReply.ACCEPTED  -> SendStatus.ACCEPTED
        DeliveryReply.SENT      -> SendStatus.SENT
        DeliveryReply.FAILED    -> SendStatus.FAILED
        else                    -> error("Unknown delivery state")
      }
      val terminal = SendStatus.FAILED == status
      val time = if (0L < source.time) { source.time } else { existing?.row?.time ?: System.currentTimeMillis() }
      if (null != existing) {
        if (existing.terminalFailure ||
          SendStatus.SENT == existing.status && SendStatus.SENT != status ||
          SendStatus.ACCEPTED == existing.status && SendStatus.SENDING == status ||
          existing.status == status && existing.row.time == time && existing.terminalFailure == terminal) {
          continue
        }
        items[key] = existing.withStatus(status, terminal = terminal, time = time)
      } else {
        val row = ChatMessage(
          --localId, time, source.sender, source.text.toByteArray(), source.mimeType.toByteArray(), source.width, source.height,
          source.durationMs, source.sizeBytes, null, null, false, false, record.operation
        )
        items[key] = Outgoing(record.peer, record.operation, null, row, status, terminal)
      }
      changed = true
    }
    return changed
  }

  fun pendingAcknowledgments() = acknowledgments.toMap()

  fun acknowledged(ids: Set<UUID>) {
    acknowledgments.keys.removeAll(ids)
    observed.removeAll(ids)
  }

  fun reconcile(room: Int, confirmed: List<ChatMessage>, onMedia: (ChatMessage, ChatAttachment) -> Unit = { _, _ -> }) {
    if (items.isEmpty()) {
      return
    }
    for (row in confirmed) {
      val item = items[row.clientId] ?: continue
      if (room == item.room && row.sender == item.row.sender && 0L < row.id) {
        items.remove(row.clientId)
        if (1 < room) {
          observed.add(checkNotNull(row.clientId))
        }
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

  // A new conversation may not have a server summary until its first submission commits.
  fun previews() = buildMap<Int, Outgoing> {
    for (item in items.values) {
      if (1 < item.room) {
        put(item.room, item)
      }
    }
  }

  fun discardRoom(room: Int) {
    items.entries.removeAll { it.value.room == room }
  }

  fun clear() {
    items.clear()
    observed.clear()
    acknowledgments.clear()
  }
}
