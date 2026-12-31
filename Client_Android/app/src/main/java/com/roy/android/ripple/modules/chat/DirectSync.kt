package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.MessageText
import com.roy.android.ripple.modules.chat.message.Outbox
import com.roy.android.ripple.modules.chat.message.Outgoing
import com.roy.android.ripple.modules.chat.message.message
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.storage.ChatDrafts
import com.roy.android.ripple.modules.storage.HomeSnapshot
import com.roy.android.ripple.modules.storage.LocalWindow

internal class DirectCall(
  val method: Int,
  val peer: Int = 0,
  val text: String = "",
  val operation: ByteArray = byteArrayOf(),
  val cursor: ByteArray = byteArrayOf(),
  val ids: LongArray = longArrayOf(),
  val everyone: Boolean = false,
  val around: Long = 0,
  val after: Long = 0,
  val outgoing: Outgoing? = null,
  val cleared: ((Boolean) -> Unit)? = null
)

// All work is serialized by ChatPresenter. Only the visible conversation owns a history window.
internal class DirectSync(
  private val wake: () -> Unit,
  private val now: () -> Long = { SystemClock.elapsedRealtime() },
  private val deleted: (Int, Long) -> Unit = { _, _ -> },
  private val outbox: Outbox = Outbox(),
  private val drafts: ChatDrafts = ChatDrafts(),
  private val onMedia: (Int, ChatMessage, ChatAttachment) -> Unit = { _, _, _ -> },
  private val changed: () -> Unit
) {
  private val queue = ArrayDeque<DirectCall>()
  private val withdrawn = mutableMapOf<Int, MutableSet<Long>>()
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

  var loaded = false
    private set

  fun restore(snapshot: HomeSnapshot) {
    if (!loaded) {
      dialogs = snapshot.dialogs
    }
  }

  val peer get() = active
  val hasWork get() = queue.isNotEmpty() || stale
  val canLoad get() = cursor.isNotEmpty() && !loading
  val status get() = errors[active] ?: 0
  val sending get() = queue.any { it.peer == active && DirectReply.SEND == it.method }
  fun draft(id: Int) = drafts.text(id)
  fun edit(id: Int, text: String) = drafts.edit(id, text)

  private data class Window(val rows: List<ChatMessage>, val cursor: ByteArray, val revision: Long, val newer: Boolean)
  private val windows = object : LinkedHashMap<Int, Window>(8, 0.75f, true) {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, Window>?) = 6 < size
  }
  var newer = false
    private set
  private var after = 0L
  var anchor = 0L

  fun select(peer: Int, saved: Long = 0L) {
    if (active == peer) {
      return
    }
    if (0 < active && messages.isNotEmpty() && messages.size <= 512) {
      windows[active] = Window(messages, cursor, revision, newer)
    }
    ++selection
    active = peer
    val latestId = dialogs[peer]?.last?.id ?: 0L
    val cached = windows.remove(peer)?.takeIf {
      if (0L == saved) {
        !it.newer && latestId <= it.rows.last().id
      } else {
        null != it.rows.message(saved)
      }
    }
    revision = cached?.revision ?: -1L
    messages = cached?.rows.orEmpty()
    cursor = cached?.cursor ?: byteArrayOf()
    newer = cached?.newer ?: false
    anchor = saved
    after = 0L
    loading = false
    stale = 0 < peer
    if (stale) {
      wake()
    }
  }

  fun showCached(peer: Int, page: LocalWindow) {
    // A live reply, even an empty one, always wins a race with disk.
    if (peer == active && messages.isEmpty() && 0L > revision && 0 == status) {
      messages = visibleRows(peer, page.rows)
      reconcile()
      newer = page.newer
      changed()
    }
  }

  private fun visibleRows(peer: Int, rows: List<ChatMessage>): List<ChatMessage> {
    val ids = withdrawn[peer] ?: return rows
    return rows.filterNot { it.id in ids }
  }

  fun removed(peer: Int, id: Long) = id in withdrawn[peer].orEmpty()

  fun withdrawals(reply: DeliveryReply): Map<Int, Set<Long>> = buildMap {
    for ((peer, ids) in reply.deleted) {
      val unseen = ids.filterNotTo(mutableSetOf()) { removed(peer, it) }
      if (unseen.isNotEmpty()) {
        put(peer, unseen)
      }
    }
  }

  fun withdraw(changes: Map<Int, Set<Long>>) {
    for ((peer, ids) in changes) {
      withdrawn.getOrPut(peer) { mutableSetOf() }
        .addAll(ids)
      windows.remove(peer)
      if (active == peer) {
        messages = messages.filterNot { it.id in ids }
        if (anchor in ids) {
          anchor = 0L
        }
        if (messages.isEmpty()) {
          cursor = byteArrayOf()
          loading = false
          newer = false
          after = 0L
        }
        revision = -1L
        stale = true
      }
      val dialog = dialogs[peer]
      if (null != dialog && dialog.last?.id in ids) {
        dialogs = dialogs + (peer to DirectReply.Dialog(peer, dialog.revision, dialog.unread, null))
      }
    }
  }

  fun restoreDeliveries(records: List<DeliveryReply.Record>) {
    // Ownership transferred to the core before the socket failed. Never enqueue a second send.
    queue.removeAll { command ->
      null != command.outgoing && records.any { it.peer == command.peer && it.operation.contentEquals(command.operation) }
    }
    reconcile()
  }

  private fun reconcile() {
    outbox.reconcile(active, messages) { row, media -> onMedia(active, row, media) }
  }

  fun moreRecent() {
    if (!loading && newer && messages.isNotEmpty()) {
      after = messages.last().id
      loading = true
      stale = true
      wake()
    }
  }

  fun latest() {
    ++selection
    after = 0L
    anchor = 0L
    revision = -1L
    loading = false
    stale = true
    wake()
  }

  fun historyAuthorized() {
    // A key grant leaves the conversation revision unchanged, including in parked windows.
    windows.clear()
    ++selection
    revision = -1L
    after = 0L
    loading = false
    stale = true
    wake()
  }

  private fun enqueue(call: DirectCall) {
    queue.addLast(call)
    errors.remove(call.peer)
    changed()
    wake()
  }

  fun send(peer: Int, sender: Int, failed: ChatMessage? = null) {
    if (active != peer || sending) {
      return
    }
    val text = failed?.text ?: MessageText.normalize(draft(peer))
    if (!MessageText.valid(text)) {
      errors[peer] = R.string.message_invalid
      changed()
      return
    }
    val item = if (null == failed) {
      edit(peer, "")
      outbox.add(peer, sender, text)
    } else {
      outbox.retry(peer, failed) ?: return
    }
    enqueue(DirectCall(DirectReply.SEND, peer, text, item.operation, outgoing = item))
  }

  fun visible(peer: Int, ids: Collection<Long>) {
    if (active != peer) {
      return
    }
    val pending = queue.filter { it.peer == peer && DirectReply.READ == it.method }.flatMap { it.ids.asList() }.toSet()
    val unread = messages.filter { it.sender == peer && !it.isRead && it.id in ids && it.id !in pending }
    if (unread.isNotEmpty()) {
      enqueue(DirectCall(DirectReply.READ, peer, ids = unread.take(RippleClient.MAX_MESSAGE_IDS).map { it.id }.toLongArray()))
    }
  }

  fun delete(peer: Int, id: Long, everyone: Boolean) {
    if (active == peer && messages.any { it.id == id } && queue.none { it.peer == peer && DirectReply.DELETE == it.method && id in it.ids }) {
      enqueue(DirectCall(DirectReply.DELETE, peer, operation = newOperationId(), ids = longArrayOf(id), everyone = everyone))
    }
  }

  fun clearPrivateHistory(peer: Int, through: Long, completed: (Boolean) -> Unit) {
    if (0 >= peer || 0L >= through || queue.any { it.peer == peer && DirectReply.CLEAR_PRIVATE_HISTORY == it.method }) {
      return
    }
    enqueue(DirectCall(DirectReply.CLEAR_PRIVATE_HISTORY, peer, operation = newOperationId(),
      ids = longArrayOf(through), everyone = true, cleared = completed))
  }

  private fun cleared(peer: Int, through: Long) {
    windows.remove(peer)
    if (active == peer) {
      messages = messages.filter { 0L > it.id || it.id > through }
      cursor = byteArrayOf()
      newer = false
      latest()
    }
    val last = dialogs[peer]?.last?.id ?: 0L
    if (last <= through) {
      dialogs = dialogs - peer
    }
  }

  private fun forget(peer: Int, id: Long) {
    windows.remove(peer)
    if (active == peer) {
      messages = messages.filterNot { id == it.id }
      if (messages.isEmpty()) {
        cursor = byteArrayOf()
        loading = false
        newer = false
        after = 0L
      }
      revision = -1L
    }
    val dialog = dialogs[peer]
    if (null != dialog && id == dialog.last?.id) {
      dialogs = dialogs + (peer to DirectReply.Dialog(peer, dialog.revision, dialog.unread, null))
    }
    deleted(peer, id)
  }

  fun earlier() {
    if (canLoad) {
      loading = true
      stale = true
      wake()
    }
  }

  private fun retryable(code: Int) = when (code) {
    RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR,
    RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> true
    else                                               -> false
  }

  suspend fun synchronize(force: Boolean, request: suspend (DirectCall) -> DirectReply): Int {
    if (!force && !hasWork && now() < nextRefresh) {
      return RippleClient.OK
    }
    val command = queue.firstOrNull()
    if (null != command) {
      val response = request(command)
      val outgoing = command.outgoing
      if (retryable(response.status)) {
        if (null == outgoing || RippleClient.REJECTED == response.status || outgoing.retryTransportOnce()) {
          return response.status
        }
        queue.removeFirst()
        outbox.complete(outgoing, response.status)
        changed()
        return response.status
      }
      queue.removeFirst()
      outgoing?.let { outbox.complete(it, response.status, response.accepted) }
      if (DirectReply.CLEAR_PRIVATE_HISTORY == command.method) {
        val success = RippleClient.OK == response.status
        if (success) {
          cleared(command.peer, command.ids.single())
        }
        command.cleared?.invoke(success)
      } else if (RippleClient.OK != response.status && RippleClient.PENDING != response.status) {
        if (null == outgoing) {
          errors[command.peer] = if (DirectReply.DELETE == command.method) { R.string.chat_delete_failed } else { R.string.private_failed }
        }
      } else if (DirectReply.DELETE == command.method) {
        command.ids.forEach { forget(command.peer, it) }
      } else if (DirectReply.SEND == command.method) {
        if (active == command.peer) {
          latest()
        }
      }
      changed()
    }
    stale = false
    val list = request(DirectCall(DirectReply.LIST))
    if (retryable(list.status)) {
      return list.status
    }
    if (RippleClient.OK != list.status) {
      if (0 < active) {
        errors[active] = R.string.private_failed
      }
      nextRefresh = now() + 15_000
      changed()
      return RippleClient.OK
    }
    nextRefresh = now() + 60_000
    dialogs = list.dialogs.associateBy({ it.peer }) { dialog ->
      val last = dialog.last
      if (null != last && removed(dialog.peer, last.id)) {
        DirectReply.Dialog(dialog.peer, dialog.revision, dialog.unread, null)
      } else {
        dialog
      }
    }
    loaded = true
    windows.keys.retainAll(dialogs.keys)
    val peer = active
    val generation = selection
    val latest = dialogs[peer]?.revision ?: 0L
    if (0 < peer && (revision != latest || loading || null != command)) {
      val append = 0L < after
      val prepend = loading && !append
      val center = if (loading) { 0L } else { anchor }
      val call = DirectCall(DirectReply.HISTORY, peer, cursor = if (prepend) { cursor } else { byteArrayOf() }, around = center, after = after)
      val reply = request(call)
      if (retryable(reply.status)) {
        stale = true
        return reply.status
      }
      if (generation != selection) {
        return RippleClient.OK
      }
      after = 0L
      loading = false
      if (RippleClient.OK != reply.status) {
        errors[peer] = R.string.private_failed
        if (RippleClient.PERMISSION_DENIED == reply.status) {
          outbox.discardRoom(peer)
          messages = emptyList()
          cursor = byteArrayOf()
          newer = false
        }
        changed()
        return RippleClient.OK
      }
      // The user reached the bottom of the cached window while this older page was in flight.
      if (0L < center && 0L == anchor && reply.hasNewer) {
        latest()
        return RippleClient.OK
      }
      if (reply.cursor.isNotEmpty() && (call.cursor.contentEquals(reply.cursor) || reply.messages.isEmpty())) {
        return RippleClient.PROTOCOL_ERROR
      }
      val rows = visibleRows(peer, reply.messages)
      messages = when {
        append  -> messages + rows.filter { it.id > call.after }
        prepend -> rows.filter { it.id < messages.first().id } + messages
        else    -> rows.map { incoming ->
          // Keeping unchanged rows avoids restarting playback or rebinding every bubble after a deletion.
          messages.message(incoming.id)?.takeIf { it.sameContent(incoming) } ?: incoming
        }
      }
      reconcile()
      if (!append) {
        cursor = reply.cursor
      }
      if (prepend) {
        // A page before the cursor says nothing about a concurrent change at the other end.
        if (revision != latest) {
          stale = true
        }
      } else {
        newer = reply.hasNewer
        revision = latest
      }
    }
    changed()
    return RippleClient.OK
  }
}
