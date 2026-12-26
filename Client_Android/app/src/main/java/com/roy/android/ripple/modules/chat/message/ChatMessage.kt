package com.roy.android.ripple.modules.chat.message

import android.content.Context
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.media.audioTime

internal typealias ChatMessage = RippleClient.Message

internal fun ChatMessage.summary(context: Context) = when {
  isImage -> context.getString(R.string.media_image)
  isAudio -> context.getString(R.string.media_audio_time, context.audioTime(durationMs))
  isVideo -> context.getString(R.string.video_message)
  else    -> text
}

internal fun List<ChatMessage>.message(id: Long): ChatMessage? {
  if (0L > id) {
    return lastOrNull { id == it.id }
  }
  // Local rows follow the sorted server window and must not participate in history searches.
  return getOrNull(binarySearch { if (0L > it.id) { 1 } else { it.id.compareTo(id) } })
}

// An echoed send replaces its optimistic row, even if the server assigns a different ID.
internal val ChatMessage.rowKey: Any get() = clientId?.let { sender to it } ?: id

internal fun arrivalStart(previous: List<ChatMessage>, rows: List<ChatMessage>, wasEmpty: Boolean): Int? {
  val last = rows.lastOrNull() ?: return null
  val tail = previous.lastOrNull() ?: return if (wasEmpty || 0L > last.id) { 0 } else { null }
  if (last.rowKey == tail.rowKey) {
    return null
  }
  val anchor = rows.indexOfLast { it.rowKey == tail.rowKey }
  if (0 > anchor) {
    return null
  }
  // A receipt can move an existing local row behind another message.
  val start = anchor + 1
  val pending = previous.asReversed().takeWhile { 0L > it.id }
  if (pending.isNotEmpty() && pending.any { it.rowKey == last.rowKey }) {
    return null
  }
  return start
}

// ListAdapter can discard a pending diff if the server echo arrives before the next frame.
// Keep the intent across submissions, but let a finger drag take ownership immediately.
internal class SendFollow {
  private var key: Any? = null
  val active get() = null != key

  fun submit(previous: List<ChatMessage>, rows: List<ChatMessage>): Boolean {
    val tail = rows.lastOrNull()
    if (null != tail && 0L > tail.id && null == previous.message(tail.id)) {
      key = tail.rowKey
      return true
    }
    if (active && rows.none { it.rowKey == key }) {
      cancel()
    }
    return false
  }

  fun laidOut(rows: List<ChatMessage>, failed: Boolean) {
    if (failed || rows.none { 0L > it.id && it.rowKey == key }) {
      cancel()
    }
  }

  fun cancel() {
    key = null
  }
}
