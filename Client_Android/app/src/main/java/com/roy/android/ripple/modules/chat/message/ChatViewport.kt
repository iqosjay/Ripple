package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.modules.storage.ReadingPosition

// The adapter is newest first. Offsets are measured from the padded bottom of the viewport.
internal data class ChatAnchor(val position: Int, val offset: Int)

// A visible newest row can still extend below the composer, especially with the keyboard open.
internal fun atMessagePageEnd(position: Int, endAfterPadding: Int, rowBottom: Int): Boolean =
  0 == position && rowBottom <= endAfterPadding

internal class ChatViewport {
  private companion object {
    val LATEST = ChatAnchor(0, 0)
  }

  var restoring: ReadingPosition? = null
    private set
  var following = false
    private set
  private var outgoing: Any? = null

  fun open(saved: ReadingPosition?) {
    restoring = saved
    following = null == saved
    outgoing = null
  }

  fun browse() {
    restoring = null
    following = false
    outgoing = null
  }

  // Only a new send may override the reader. A pending row already present on entry may not.
  fun submit(previous: List<ChatMessage>, rows: List<ChatMessage>): Boolean {
    val last = rows.lastOrNull()
    if (null != last && 0L > last.id && (null == restoring || previous.isNotEmpty()) && null == previous.message(last.id)) {
      open(null)
      outgoing = last.rowKey
      return true
    }
    if (null != outgoing && rows.none { it.rowKey == outgoing && 0L > it.id }) {
      outgoing = null
    }
    return false
  }

  // Resolve after the diff commits so prepended history and coalesced receipts use the winning list.
  fun anchor(rows: List<ChatMessage>, newer: Boolean): ChatAnchor? {
    if (rows.isEmpty()) {
      return null
    }
    val saved = restoring
    if (null != saved) {
      val index = saved.resolve(rows.map { it.id })
      if (0 > index) {
        return null
      }
      val offset = if (saved.message == rows[index].id) { saved.bottomOffset } else { 0 }
      return ChatAnchor(rows.lastIndex - index, offset)
    }
    return if (following && (!newer || null != outgoing)) { LATEST } else { null }
  }

  fun laidOut(failed: Boolean) {
    restoring = null
    if (failed && null != outgoing) {
      browse()
    }
  }
}
