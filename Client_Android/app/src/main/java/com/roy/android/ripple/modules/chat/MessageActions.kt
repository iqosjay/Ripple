package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient

internal fun List<ChatMessage>.message(id: Long): ChatMessage? = getOrNull(binarySearchBy(id) { it.id })

internal fun List<ChatMessage>.unreadCount(userId: Int) = count { userId != it.sender && !it.isRead }

// Only the presenter mutates these sets. A sync sequence never implies that any row was seen.
internal class MessageActions {
  private val reads = linkedSetOf<Long>()
  private var limit = DemoClient.MAX_MESSAGE_IDS
  private val deletes = mutableSetOf<Long>()
  val hasReads get() = reads.isNotEmpty()

  fun queueRead(state: ChatState, visible: Collection<Long>): Boolean {
    var changed = false
    for (id in visible) {
      val row = state.messages.message(id) ?: continue
      if (row.sender != state.userId && !row.isRead && id !in deletes && reads.add(id)) {
        changed = true
      }
    }
    return changed
  }

  fun readBatch() = reads.take(limit).toLongArray()

  fun missingRead(ids: LongArray) {
    // Isolate a stale ID even if the replacement server has no corresponding tombstone.
    if (1 == ids.size) {
      finishReads(ids)
    } else {
      limit = ids.size / 2
    }
  }

  fun finishReads(ids: LongArray) {
    limit = DemoClient.MAX_MESSAGE_IDS
    for (id in ids) {
      reads.remove(id)
    }
  }

  fun queueDelete(state: ChatState, id: Long, forEveryone: Boolean): Boolean {
    val row = state.messages.message(id) ?: return false
    if (id in deletes || (forEveryone && row.sender != state.userId)) {
      return false
    }
    deletes.add(id)
    reads.remove(id)
    return true
  }

  fun finishDelete(id: Long) {
    deletes.remove(id)
  }

  fun reconcile(messages: List<ChatMessage>) {
    // A delete or read from another device can race an in-flight request.
    reads.removeAll { messages.message(it)?.isRead ?: true }
  }

  fun clear() {
    limit = DemoClient.MAX_MESSAGE_IDS
    reads.clear()
    deletes.clear()
  }
}
