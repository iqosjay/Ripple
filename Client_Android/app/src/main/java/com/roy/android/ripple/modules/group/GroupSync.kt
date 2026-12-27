package com.roy.android.ripple.modules.group

import android.graphics.Bitmap
import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.MessageText
import com.roy.android.ripple.modules.chat.message.message
import com.roy.android.ripple.modules.chat.message.Outbox
import com.roy.android.ripple.modules.chat.message.Outgoing
import com.roy.android.ripple.modules.group.GroupAction
import com.roy.android.ripple.modules.group.GroupCreatePresenter
import com.roy.android.ripple.modules.group.GroupDetails
import com.roy.android.ripple.modules.group.GroupJoinPolicy
import com.roy.android.ripple.modules.group.GroupMember
import com.roy.android.ripple.modules.group.GroupRepository
import com.roy.android.ripple.modules.group.GroupRole
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.storage.ChatDrafts
import com.roy.android.ripple.modules.storage.ChatHistory
import com.roy.android.ripple.modules.storage.HomeSnapshot
import com.roy.android.ripple.modules.storage.LocalWindow
import java.nio.ByteBuffer
import java.util.UUID
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.withContext

internal data class GroupThread(
  val id: Int,
  val owner: Int,
  val name: String,
  val revision: Long = 0,
  val messages: List<ChatMessage> = emptyList(),
  val earlier: ByteArray = byteArrayOf(),
  val newer: Boolean = false,
  val recent: ChatMessage? = null,
  val members: Map<Int, String> = emptyMap(),
  val muted: Boolean = false,
  val description: String = "",
  val avatarId: ByteArray = byteArrayOf(),
  val photo: Bitmap? = null,
  val avatarPending: Boolean = false
) {
  fun details(viewer: Int): GroupDetails {
    fun role(id: Int) = if (owner == id) { GroupRole.OWNER } else { GroupRole.MEMBER }
    val roster = members.map { GroupMember(it.key, it.value, role(it.key)) }.sortedBy { it.userId != owner }
    return GroupDetails(id, name, viewer, owner, role(viewer), GroupJoinPolicy.OPEN, muted, roster, description = description, photo = photo)
  }

  // If a burst spans more than one batch, restart at the newest window. The cursor
  // then walks the gap instead of splicing two disjoint runs into one timeline.
  fun latest(batch: List<ChatMessage>, cursor: ByteArray, version: Long): GroupThread {
    val last = messages.lastOrNull()?.id
    if (null == last || batch.none { it.id == last }) {
      return copy(messages = batch, earlier = cursor, revision = version)
    }
    return copy(messages = messages + batch.filter { it.id > last }, revision = version)
  }

  fun prepend(batch: List<ChatMessage>, cursor: ByteArray): GroupThread {
    val first = messages.firstOrNull()?.id ?: Long.MAX_VALUE
    return copy(messages = batch.filter { it.id < first } + messages, earlier = cursor)
  }
}

internal class GroupCall(
  val method: Int,
  val id: Int = 0,
  val text: String = "",
  val operation: ByteArray = byteArrayOf(),
  val cursor: ByteArray = byteArrayOf(),
  val description: String = "",
  val avatar: ByteArray = byteArrayOf(),
  val around: Long = 0,
  val after: Long = 0,
  val latest: Boolean = false,
  val outgoing: Outgoing? = null
) {
  val result = CompletableDeferred<GroupReply>()
}

// Only the presenter's exchange loop may call the native client. Keep commands and
// drafts on the main thread, scoped to the lifetime of one authenticated account.
internal class GroupSync(
  private val wake: () -> Unit,
  private val now: () -> Long = { SystemClock.elapsedRealtime() },
  private val history: ChatHistory? = null,
  private val outbox: Outbox = Outbox(),
  private val changed: () -> Unit
) : GroupRepository {
  private val pending = ArrayDeque<GroupCall>()
  private val snapshots = MutableStateFlow<Map<Int, GroupDetails>>(emptyMap())
  private val drafts = history?.drafts ?: ChatDrafts()
  private val errors = mutableMapOf<Int, Int>()
  private var viewer = 0
  private var active = 0
  private var nextRefresh = 0L
  private var refreshMembers = false
  private var unsupported = false
  private var selection = 0L
  private var closed = false
  private var watching = false
  private var backlog = false
  var threads: Map<Int, GroupThread> = emptyMap()
    private set

  var loaded = false
    private set
  val listReady get() = loaded || unsupported
  val hasWork get() = pending.isNotEmpty() || backlog
  val timeoutMs get() = when {
    watching || unsupported || threads.isEmpty() -> 20_000
    0 < active                                   -> 1_000
    else                                         -> 5_000
  }

  fun restore(snapshot: HomeSnapshot, photos: Map<Int, Bitmap>) {
    if (!loaded) {
      // No cached room has a synchronized message window. A missing JPEG must also be fetched again.
      threads = snapshot.groups.mapValues { (id, room) ->
        val photo = photos[-id]
        room.copy(photo = photo, avatarPending = room.avatarId.isNotEmpty() && null == photo)
      }
    }
  }

  // Losing membership hides a draft immediately without erasing the author's local copy.
  private fun accessible(id: Int) = !closed && (!loaded || id in threads)

  fun draft(id: Int) = if (accessible(id)) { drafts.text(-id) } else { "" }

  fun edit(id: Int, value: String) {
    if (accessible(id)) {
      drafts.edit(-id, value)
    }
  }

  fun select(id: Int, saved: Long = 0L) {
    ++selection
    active = id
    if (0 < id) {
      val room = threads[id]
      if (0L == saved && null != room && (room.newer || pending.any { it.id == id && 0L < it.around })) {
        requestLatest(id)
      } else if (null != room && !loading(id) && 0L < saved && null == room.messages.message(saved)) {
        enqueue(GroupCall(GroupReply.HISTORY, id, around = saved))
      }
      refreshMembers = true
      nextRefresh = 0
      wake()
    }
  }

  fun showCached(id: Int, anchor: Long, page: LocalWindow) {
    val room = threads[id] ?: return
    val waiting = 0L < anchor && pending.any { it.id == id && it.around == anchor }
    if (active == id && (waiting || (0L == room.revision && room.messages.isEmpty()))) {
      threads = threads + (id to room.copy(messages = page.rows, earlier = byteArrayOf(), newer = page.newer))
      changed()
    }
  }

  fun sending(id: Int) = pending.any { it.id == id && GroupReply.SEND == it.method }
  fun loading(id: Int) = pending.any { it.id == id && GroupReply.HISTORY == it.method }
  fun status(id: Int) = errors[id] ?: 0

  private fun enqueue(call: GroupCall) {
    pending.addLast(call)
    errors.remove(call.id)
    changed()
    wake()
  }

  val creation = GroupCreatePresenter(::enqueue)

  fun send(id: Int, failed: ChatMessage? = null) {
    if (sending(id) || id !in threads || 0 >= viewer) {
      return
    }
    val text = failed?.text ?: MessageText.normalize(draft(id))
    if (!MessageText.valid(text)) {
      errors[id] = R.string.message_invalid
      changed()
      return
    }
    val item = if (null == failed) {
      edit(id, "")
      outbox.add(-id, viewer, text)
    } else {
      outbox.retry(-id, failed) ?: return
    }
    enqueue(GroupCall(GroupReply.SEND, id, text, item.operation, outgoing = item))
  }

  fun moreRecent(id: Int, latest: Boolean) {
    val room = threads[id] ?: return
    if (!room.newer) {
      return
    }
    if (latest) {
      requestLatest(id)
    } else if (!loading(id) && room.messages.isNotEmpty()) {
      enqueue(GroupCall(GroupReply.HISTORY, id, after = room.messages.last().id))
    }
  }

  // A jump to the present must survive an older pagination request already in the queue.
  private fun requestLatest(id: Int) {
    if (pending.none { it.id == id && it.latest }) {
      enqueue(GroupCall(GroupReply.HISTORY, id, latest = true))
    }
  }

  fun earlier(id: Int) {
    val cursor = threads[id]?.earlier ?: return
    if (cursor.isNotEmpty() && !loading(id)) {
      enqueue(GroupCall(GroupReply.HISTORY, id, cursor = cursor))
    }
  }

  override fun observe(groupId: Int) = snapshots.mapNotNull { it[groupId] }.distinctUntilChanged()

  override suspend fun execute(groupId: Int, action: GroupAction, operationId: UUID) {
    check(snapshots.value[groupId]?.allows(action) ?: false)
    val key = ByteBuffer.allocate(16).putLong(operationId.mostSignificantBits).putLong(operationId.leastSignificantBits).array()
    val call = when (action) {
      is GroupAction.Mute       -> GroupCall(GroupReply.MUTE, groupId, if (action.muted) { "1" } else { "0" }, key)
      GroupAction.Dissolve      -> GroupCall(GroupReply.DISSOLVE, groupId, operation = key)
      GroupAction.Leave         -> GroupCall(GroupReply.LEAVE, groupId, operation = key)
      is GroupAction.DecideJoin -> error("Only open groups are supported")
    }
    enqueue(call)
    check(RippleClient.OK == call.result.await().status)
  }

  fun close() {
    closed = true
    pending.forEach { it.result.cancel() }
    pending.clear()
    errors.clear()
    snapshots.value = emptyMap()
    threads = emptyMap()
  }

  private fun update(next: Map<Int, GroupThread>) {
    if (threads == next) {
      return
    }
    val removed = threads.keys - next.keys
    for (id in removed) {
      outbox.discardRoom(-id)
      errors.remove(id)
    }
    for (room in next.values) {
      outbox.reconcile(-room.id, room.messages) { message, media ->
        history?.saveAttachment(-room.id, message, media.data)
      }
    }
    threads = next
    val details = snapshots.value.toMutableMap()
    for (id in removed) {
      details[id]?.let {
        // Keep the access-loss signal without retaining images or group text after leaving.
        details[id] = it.copy(dissolved = true, members = emptyList(), description = "", photo = null)
      }
    }
    for (thread in next.values) {
      if (thread.members.isNotEmpty()) {
        details[thread.id] = thread.details(viewer)
      }
    }
    snapshots.value = details
    changed()
  }

  private fun complete(call: GroupCall, reply: GroupReply) {
    pending.removeFirst()
    call.outgoing?.let { outbox.complete(it, reply.status) }
    val id = call.id
    val room = threads[id]
    if (RippleClient.OK == reply.status) {
      when (call.method) {
        GroupReply.CREATE                         -> {
          val group = reply.groups.single()
          update(threads + (group.id to GroupThread(group.id, group.owner, group.name, description = group.description)))
        }
        GroupReply.HISTORY                        -> if (null != room) {
          val result = when {
            call.latest || 0L < call.around          -> room.copy(messages = reply.messages.toList(), earlier = reply.cursor, newer = reply.hasNewer)
            0L < call.after                         -> room.copy(messages = room.messages + reply.messages.filter { it.id > call.after }, newer = reply.hasNewer)
            call.cursor.contentEquals(room.earlier) -> room.prepend(reply.messages, reply.cursor)
            else                                    -> room
          }
          update(threads + (id to result))
        }
        GroupReply.MUTE                           -> if (null != room) {
          update(threads + (id to room.copy(muted = "1" == call.text)))
        }
        GroupReply.LEAVE, GroupReply.DISSOLVE     -> update(threads - id)
      }
    } else if (GroupReply.HISTORY == call.method) {
      errors[id] = R.string.group_action_failed
    }
    creation.complete(call, reply)
    changed()
    call.result.complete(reply)
  }

  private fun retryable(status: Int) = when (status) {
    RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR,
    RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> true
    else                                               -> false
  }

  suspend fun synchronize(
    userId: Int,
    force: Boolean,
    request: suspend (GroupCall) -> GroupReply
  ): Int {
    viewer = userId
    val command = pending.firstOrNull()
    if (null != command) {
      val answer = request(command)
      if (retryable(answer.status)) {
        val item = command.outgoing
        if (null != item && RippleClient.REJECTED != answer.status && !item.retryTransportOnce()) {
          complete(command, answer)
        }
        return answer.status
      }
      complete(command, answer)
      nextRefresh = 0
    }
    if (!force && null == command && !backlog && (unsupported || now() < nextRefresh)) {
      return RippleClient.OK
    }
    backlog = false
    val listing = request(GroupCall(GroupReply.LIST))
    if (retryable(listing.status)) {
      return listing.status
    }
    unsupported = RippleClient.UNSUPPORTED == listing.status
    if (RippleClient.OK != listing.status) {
      nextRefresh = now() + 20_000
      return RippleClient.OK
    }
    watching = listing.watching
    val next = listing.groups.associate { group ->
      val room = threads[group.id] ?: GroupThread(group.id, group.owner, group.name)
      val same = group.avatarId.contentEquals(room.avatarId)
      group.id to room.copy(
        name = group.name, owner = group.owner, muted = group.id in listing.muted, description = group.description,
        avatarId = if (same) { room.avatarId } else { group.avatarId }, photo = if (same) { room.photo } else { null },
        avatarPending = group.avatarId.isNotEmpty() && (!same || room.avatarPending)
      )
    }.toMutableMap()
    if (creation.listed(next.keys)) {
      changed()
    }
    this.loaded = true
    update(next.toMap())
    val current = selection
    // Yield to private sends and incoming events between batches on accounts with many groups.
    var loaded = 0
    var failed = false
    for (group in listing.groups.sortedBy { it.id != active }) {
      val id = group.id
      var room = next.getValue(id)
      // Avoid downloading every image on every list invalidation. Limit catch-up to two rooms at a time.
      val needsAvatar = room.avatarPending
      val stale = group.revision != room.revision
      if (stale || needsAvatar) {
        if (2 <= loaded) {
          backlog = !failed
          break
        }
        ++loaded
      }
      if (needsAvatar) {
        val cached = history?.photo(-id, group.avatarId, 192)
        if (null != cached) {
          room = room.copy(photo = cached, avatarPending = false)
          next[id] = room
        }
      }
      if (room.avatarPending) {
        val reply = request(GroupCall(GroupReply.GET, id))
        if (retryable(reply.status)) {
          return reply.status
        }
        if (RippleClient.PERMISSION_DENIED == reply.status || RippleClient.NOT_FOUND == reply.status) {
          next.remove(id)
          continue
        }
        val data = reply.groups.singleOrNull()
        if (RippleClient.OK == reply.status && null != data && data.id == id && data.avatarId.contentEquals(group.avatarId)) {
          val image = try {
            withContext(Dispatchers.Default) { ChatAttachment.decode(data.avatar, 192) }
          } catch (x: Throwable) {
            currentCoroutineContext().ensureActive()
            null
          }
          if (null != image) {
            history?.savePhoto(-id, data.avatarId, data.avatar)
          }
          room = room.copy(photo = image, avatarPending = false)
          next[id] = room
        } else {
          failed = true
        }
      }
      if (stale) {
        val history = request(GroupCall(GroupReply.HISTORY, id))
        if (retryable(history.status)) {
          return history.status
        }
        if (RippleClient.OK != history.status) {
          if (RippleClient.PERMISSION_DENIED == history.status || RippleClient.NOT_FOUND == history.status) {
            next.remove(id)
          } else {
            failed = true
          }
          continue
        }
        val recent = history.messages.lastOrNull()
        room = if (room.newer && (command?.method != GroupReply.SEND || command.id != id)) {
          room.copy(revision = group.revision, recent = recent)
        } else {
          room.latest(history.messages, history.cursor, group.revision).copy(recent = recent, newer = false)
        }
        next[id] = room
      }
      if (active == id && (force || stale || refreshMembers || room.members.isEmpty())) {
        val members = request(GroupCall(GroupReply.MEMBERS, id))
        if (retryable(members.status)) {
          return members.status
        }
        if (RippleClient.OK != members.status) {
          if (RippleClient.PERMISSION_DENIED == members.status || RippleClient.NOT_FOUND == members.status) {
            next.remove(id)
          }
          continue
        }
        room = room.copy(members = members.members)
        if (active == id) {
          refreshMembers = false
        }
        next[id] = room
      }
    }
    this.loaded = true
    update(next.toMap())
    // An activity can change while an older room is waiting for its history RPC.
    if (current != selection && 0 < active) {
      backlog = true
    }
    nextRefresh = now() + timeoutMs
    return RippleClient.OK
  }
}
