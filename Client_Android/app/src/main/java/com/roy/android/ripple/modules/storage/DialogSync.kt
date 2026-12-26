package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.DialogReply
import com.roy.android.ripple.core.RippleClient
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class DialogSettings(
  val revision: Long = 0L,
  val flags: Int = 0,
  val hiddenThrough: Long = -1L,
  val dirty: Int = 0
) {
  val pinned get() = 0 != flags and DialogReply.PINNED
  val muted get() = 0 != flags and DialogReply.MUTED
  val archived get() = 0 != flags and DialogReply.ARCHIVED
  fun visible(last: Long) = hiddenThrough < last

  fun encode(): ByteArray = ByteBuffer.allocate(24).putLong(revision).putInt(flags).putLong(hiddenThrough).putInt(dirty).array()

  companion object {
    const val TEXT = 8
    const val VISIBILITY = 16

    fun decode(bytes: ByteArray) = ByteBuffer.wrap(bytes).run {
      DialogSettings(long, int, long, int)
    }
  }
}

internal class DialogSync(
  private val text: (Int) -> String,
  private val store: (Int, DialogSettings, String) -> Unit
) {
  private val settings = mutableMapOf<Int, DialogSettings>()
  private val ready = linkedSetOf<Int>()
  private var cursor = 0L
  private var unsupported = false
  var changed: (() -> Unit)? = null
  var failed: (() -> Unit)? = null
  val hasWork get() = !unsupported && ready.isNotEmpty()

  fun restore(saved: Map<Int, DialogSettings>, legacy: Set<Int>) {
    for ((room, value) in saved) {
      settings[room] = value
      if (0 != value.dirty) {
        ready.add(room)
      }
    }
    for (room in legacy - saved.keys) {
      edited(room)
      ready.add(room)
    }
  }

  fun clear() {
    cursor = 0
    unsupported = false
    settings.clear()
    ready.clear()
  }

  operator fun get(room: Int) = settings[room] ?: DialogSettings()

  private fun save(room: Int, value: DialogSettings, draft: String = text(room)) {
    settings[room] = value
    store(room, value, draft)
  }

  fun edited(room: Int) {
    val old = get(room)
    save(room, old.copy(dirty = old.dirty or DialogSettings.TEXT, hiddenThrough = -1))
  }

  // The local encrypted draft is current on each keystroke. Network writes happen on leave or send.
  fun flush(room: Int) {
    if (0 != get(room).dirty && ready.add(room)) {
      changed?.invoke()
    }
  }

  fun set(room: Int, flag: Int, enabled: Boolean) {
    val old = get(room)
    val mask = if (DialogReply.ARCHIVED == flag) { flag or DialogReply.PINNED } else { flag }
    val flags = (old.flags and mask.inv()) or if (enabled) { flag } else { 0 }
    save(room, old.copy(flags = flags, dirty = old.dirty or mask))
    flush(room)
  }

  fun dismiss(room: Int, last: Long) {
    val old = get(room)
    val reset = DialogReply.PINNED or DialogReply.ARCHIVED
    save(room, old.copy(flags = old.flags and reset.inv(), hiddenThrough = last, dirty = old.dirty or reset or DialogSettings.VISIBILITY or DialogSettings.TEXT), "")
    flush(room)
  }

  internal fun merge(room: Int, remote: DialogSettings, draft: String, acknowledged: DialogSettings? = null) {
    val local = get(room)
    if (local.revision > remote.revision) {
      return
    }
    // A keystroke or second toolbar action during the RPC belongs to the next edit.
    val dirty = if (local === acknowledged) { 0 } else { local.dirty }
    val flags = (local.flags and dirty) or (remote.flags and dirty.inv())
    val writing = 0 != dirty and DialogSettings.TEXT
    val hidden = if (writing || 0 != dirty and DialogSettings.VISIBILITY) { local.hiddenThrough } else { remote.hiddenThrough }
    val next = remote.copy(flags = flags, dirty = dirty, hiddenThrough = hidden)
    if (0 == dirty) {
      ready.remove(room)
    }
    val value = if (writing) { text(room) } else { draft }
    if (local != next || text(room) != value) {
      save(room, next, value)
      changed?.invoke()
    }
  }

  suspend fun synchronize(link: RippleClient, refresh: Boolean): Int {
    if (unsupported && !refresh) {
      return RippleClient.OK
    }
    val room = ready.firstOrNull()
    if (null != room) {
      val pending = get(room)
      val draft = if (0 != pending.dirty and DialogSettings.TEXT) { text(room) } else { null }
      val hidden = if (0 != pending.dirty and DialogSettings.VISIBILITY) { pending.hiddenThrough } else { DialogReply.KEEP_VISIBILITY }
      val result = withContext(Dispatchers.IO) { link.dialogs(room, pending.revision, draft, pending.dirty, pending.flags, hidden) }
      when (result.status) {
        RippleClient.OK          -> {
          val row = result.rows.single()
          merge(room, DialogSettings(row.revision, row.flags, row.hiddenThrough), row.draft, if (result.conflict) { null } else { pending })
        }
        RippleClient.UNSUPPORTED -> unsupported = true
        RippleClient.INVALID, RippleClient.NOT_FOUND, RippleClient.PERMISSION_DENIED -> {
          ready.remove(room)
          failed?.invoke()
        }
        else                     -> return result.status
      }
    }
    if (refresh) {
      do {
        val page = withContext(Dispatchers.IO) { link.dialogs(0, cursor, null, 0, 0, DialogReply.KEEP_VISIBILITY) }
        if (RippleClient.UNSUPPORTED == page.status) {
          unsupported = true
          return RippleClient.OK
        }
        if (RippleClient.OK != page.status) {
          return page.status
        }
        unsupported = false
        for (row in page.rows) {
          merge(row.room, DialogSettings(row.revision, row.flags, row.hiddenThrough), row.draft)
          cursor = row.revision
        }
      } while (page.more)
    }
    return RippleClient.OK
  }
}
