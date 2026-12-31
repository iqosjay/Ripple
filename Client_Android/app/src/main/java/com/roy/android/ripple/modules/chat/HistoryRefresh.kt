package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.storage.ChatHistory
import com.roy.android.ripple.modules.storage.HistoryVersion
import com.roy.android.ripple.modules.storage.HomeSnapshot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class HistoryPage(val status: Int, val rows: List<ChatMessage>, val cursor: ByteArray)

// Share the foreground connection. A single older page goes to the back of the queue after each exchange.
internal class HistoryRefresh(private val history: ChatHistory) {
  private class Task(val room: Int, val target: HistoryVersion, val generation: Long) {
    var before = Long.MAX_VALUE
    var cursor = byteArrayOf()
    var page: HistoryPage? = null
  }

  private val pending = linkedMapOf<Int, Task>()
  private val stored = mutableMapOf<Int, HistoryVersion>()
  private val observed = mutableMapOf<Int, HistoryVersion>()
  private val recent = mutableMapOf<Int, HistoryPage>()
  private var enabled = false
  val hasWork get() = pending.isNotEmpty()

  // Key grants change what can be decrypted without changing message revisions.
  fun invalidatePrivate() {
    pending.keys.removeAll { 1 < it }
    stored.keys.removeAll { 1 < it }
    observed.keys.removeAll { 1 < it }
    recent.keys.removeAll { 1 < it }
  }

  fun invalidate(room: Int) {
    pending.remove(room)
    recent.remove(room)
    observed.remove(room)
  }

  suspend fun open() {
    pending.clear()
    recent.clear()
    observed.clear()
    stored.clear()
    val versions = history.versions()
    enabled = null != versions
    stored.putAll(versions.orEmpty())
  }

  fun received(room: Int, latest: Boolean, page: HistoryPage) {
    if (!enabled || RippleClient.OK != page.status) {
      return
    }
    if (latest) {
      recent[room] = page
    } else {
      history.saveVisible(room, page.rows)
    }
  }

  fun schedule(snapshot: HomeSnapshot) {
    if (!enabled) {
      return
    }
    val versions = buildMap {
      for ((id, dialog) in snapshot.dialogs) {
        put(id, HistoryVersion(dialog.revision, dialog.last?.id ?: 0L))
      }
      for ((id, group) in snapshot.groups) {
        if (0L < group.revision) {
          put(-id, HistoryVersion(group.revision, group.recent?.id ?: 0L))
        }
      }
    }
    pending.keys.retainAll(versions.keys)
    observed.keys.retainAll(versions.keys)
    stored.keys.retainAll(snapshot.dialogs.keys + snapshot.groups.keys.map { -it })
    for ((room, version) in versions.entries.sortedByDescending { (key, _) ->
      snapshot.dialogs[key]?.last?.time ?: snapshot.groups[-key]?.recent?.time ?: 0L
    }) {
      if (version != observed.put(room, version)) {
        pending.remove(room)
        if (stored[room] != version) {
          pending[room] = Task(room, version, history.clearGeneration)
        }
      }
      val page = recent[room] ?: continue
      val task = pending[room]
      if (null != task && task.cursor.isEmpty()) {
        task.page = page
      } else {
        history.saveVisible(room, page.rows)
      }
    }
    recent.clear()
  }

  suspend fun next(request: suspend (Int, ByteArray) -> HistoryPage): Int {
    val task = pending.values.firstOrNull() ?: return RippleClient.OK
    val room = task.room
    pending.remove(room)
    if (history.clearGeneration != task.generation) {
      stored.remove(room)
      return RippleClient.OK
    }
    val page = task.page ?: request(room, task.cursor)
    task.page = null
    if (RippleClient.OK != page.status) {
      if (page.status == RippleClient.PERMISSION_DENIED || page.status == RippleClient.NOT_FOUND) {
        history.storePage(room, emptyList(), 1L..Long.MAX_VALUE, null, task.generation)
        stored.remove(room)
        return RippleClient.OK
      }
      if (RippleClient.UNAVAILABLE == page.status || RippleClient.REJECTED == page.status) {
        pending[room] = task
        return page.status
      }
      return RippleClient.OK
    }
    val first = page.rows.firstOrNull()?.id ?: 0L
    if (page.cursor.isNotEmpty() && (1L >= first || task.cursor.contentEquals(page.cursor)) ||
      page.rows.any { it.id !in 1L..task.before } || page.rows.zipWithNext().any { (a, b) -> b.id <= a.id }) {
      return RippleClient.PROTOCOL_ERROR
    }
    // A single append cannot hide older rows. Other changes may be recalls, so reconcile every covered interval.
    val previous = stored[room]
    val appended = null != previous && previous.revision + 1 == task.target.revision && previous.last < task.target.last &&
      page.rows.any { it.id == previous.last }
    val lower = if (page.cursor.isEmpty()) { 1L } else { first }
    val done = page.cursor.isEmpty() || appended
    if (history.storePage(room, page.rows, lower..task.before, task.target.takeIf { done }, task.generation)) {
      if (done) {
        stored[room] = task.target
      } else {
        task.before = lower - 1
        task.cursor = page.cursor
        pending[room] = task
      }
    }
    return RippleClient.OK
  }

  suspend fun exchange(link: RippleClient) = next { room, cursor ->
    withContext(Dispatchers.IO) {
      if (0 < room) {
        val reply = link.direct(DirectReply.HISTORY, room, byteArrayOf(), "", cursor, longArrayOf(), false, 0L, 0L)
        HistoryPage(reply.status, reply.messages, reply.cursor)
      } else {
        val reply = link.group(GroupReply.HISTORY, -room, byteArrayOf(), "", cursor, "", byteArrayOf(), 0L, 0L)
        HistoryPage(reply.status, reply.messages, reply.cursor)
      }
    }
  }
}
