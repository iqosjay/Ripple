package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.core.DirectReply

internal class DirectCall(
  val method: Int,
  val peer: Int = 0,
  val text: String = "",
  val operation: ByteArray = byteArrayOf(),
  val cursor: ByteArray = byteArrayOf(),
  val ids: LongArray = longArrayOf(),
  val everyone: Boolean = false
)

// All work is serialized by ChatPresenter. Only the visible conversation owns a history window.
internal class DirectSync(
  private val wake: () -> Unit,
  private val now: () -> Long = { SystemClock.elapsedRealtime() },
  private val changed: () -> Unit
) {
  private val queue = ArrayDeque<DirectCall>()
  private val drafts = mutableMapOf<Int, String>()
  private val errors = mutableMapOf<Int, Int>()
  private var active = 0
  private var revision = -1L
  private var selection = 0L
  private var nextRefresh = 0L
  private var cursor = byteArrayOf()
  private var loading = false
  private var stale = false
  var dialogs: Map<Int, DirectReply.Dialog> = emptyMap()
    private set
  var messages = emptyList<ChatMessage>()
    private set

  val peer get() = active
  val hasWork get() = queue.isNotEmpty() || stale
  val canLoad get() = cursor.isNotEmpty() && !loading
  val status get() = errors[active] ?: 0
  val sending get() = queue.any { it.peer == active && DirectReply.SEND == it.method }
  fun draft(id: Int) = drafts[id].orEmpty()

  fun edit(id: Int, text: String) {
    if (text.isEmpty()) {
      drafts.remove(id)
    } else {
      drafts[id] = text
    }
  }

  fun select(peer: Int) {
    if (active == peer) {
      return
    }
    ++selection
    active = peer
    revision = -1L
    messages = emptyList()
    cursor = byteArrayOf()
    loading = false
    stale = 0 < peer
    if (stale) {
      wake()
    }
  }

  private fun enqueue(call: DirectCall) {
    queue.addLast(call)
    errors.remove(call.peer)
    changed()
    wake()
  }

  fun send(peer: Int) {
    if (active != peer || sending) {
      return
    }
    val text = MessageText.normalize(draft(peer))
    if (!MessageText.valid(text)) {
      errors[peer] = R.string.demo_invalid_message
      changed()
      return
    }
    enqueue(DirectCall(DirectReply.SEND, peer, text, newOperationId()))
  }

  fun visible(peer: Int, ids: Collection<Long>) {
    if (active != peer) {
      return
    }
    val pending = queue.filter { it.peer == peer && DirectReply.READ == it.method }.flatMap { it.ids.asList() }.toSet()
    val unread = messages.filter { it.sender == peer && !it.isRead && it.id in ids && it.id !in pending }
    if (unread.isNotEmpty()) {
      enqueue(DirectCall(DirectReply.READ, peer, ids = unread.take(DemoClient.MAX_MESSAGE_IDS).map { it.id }.toLongArray()))
    }
  }

  fun delete(peer: Int, id: Long, everyone: Boolean) {
    if (active == peer && messages.any { it.id == id } && queue.none { it.peer == peer && DirectReply.DELETE == it.method && id in it.ids }) {
      enqueue(DirectCall(DirectReply.DELETE, peer, operation = newOperationId(), ids = longArrayOf(id), everyone = everyone))
    }
  }

  fun earlier() {
    if (canLoad) {
      loading = true
      stale = true
      wake()
    }
  }

  private fun retryable(code: Int) = when (code) {
    DemoClient.IO_ERROR, DemoClient.TIMEOUT, DemoClient.TLS_ERROR,
    DemoClient.PROTOCOL_ERROR, DemoClient.REJECTED -> true
    else                                          -> false
  }

  suspend fun synchronize(force: Boolean, request: suspend (DirectCall) -> DirectReply): Int {
    if (!force && !hasWork && now() < nextRefresh) {
      return DemoClient.OK
    }
    val command = queue.firstOrNull()
    if (null != command) {
      val response = request(command)
      if (retryable(response.status)) {
        return response.status
      }
      queue.removeFirst()
      if (DemoClient.OK != response.status) {
        errors[command.peer] = if (DirectReply.DELETE == command.method) { R.string.chat_delete_failed } else { R.string.private_failed }
      } else if (DirectReply.SEND == command.method && command.text == MessageText.normalize(draft(command.peer))) {
        edit(command.peer, "")
      }
      changed()
    }
    stale = false
    val list = request(DirectCall(DirectReply.LIST))
    if (retryable(list.status)) {
      return list.status
    }
    if (DemoClient.OK != list.status) {
      if (0 < active) {
        errors[active] = R.string.private_failed
      }
      nextRefresh = now() + 15_000
      changed()
      return DemoClient.OK
    }
    nextRefresh = now() + 60_000
    dialogs = list.dialogs.associateBy { it.peer }
    val peer = active
    val generation = selection
    val latest = dialogs[peer]?.revision ?: 0L
    if (0 < peer && (revision != latest || loading || null != command)) {
      // A receipt or a deletion can change an earlier page. Re-read the loaded window on revision changes.
      val prepend = loading && revision == latest
      var token = if (prepend) { cursor } else { byteArrayOf() }
      val lowerBound = messages.firstOrNull()?.id
      val rows = ArrayDeque<ChatMessage>()
      do {
        val reply = request(DirectCall(DirectReply.HISTORY, peer, cursor = token))
        if (retryable(reply.status)) {
          return reply.status
        }
        if (selection != generation) {
          changed()
          return DemoClient.OK
        }
        if (DemoClient.OK != reply.status) {
          errors[peer] = R.string.private_failed
          if (DemoClient.PERMISSION_DENIED == reply.status) {
            messages = emptyList()
            cursor = byteArrayOf()
          }
          loading = false
          changed()
          return DemoClient.OK
        }
        if (reply.cursor.isNotEmpty() && (token.contentEquals(reply.cursor) || reply.messages.isEmpty())) {
          return DemoClient.PROTOCOL_ERROR
        }
        reply.messages.asReversed().forEach { rows.addFirst(it) }
        token = reply.cursor
      } while (!prepend && token.isNotEmpty() && null != lowerBound && rows.first().id > lowerBound && 1024 > rows.size)
      messages = if (prepend) { rows + messages } else { rows.toList() }
      cursor = token
      revision = latest
      loading = false
    }
    changed()
    return DemoClient.OK
  }
}
