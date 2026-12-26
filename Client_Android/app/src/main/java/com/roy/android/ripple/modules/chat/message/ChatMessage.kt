package com.roy.android.ripple.modules.chat.message

import android.content.Context
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.media.audioTime

internal typealias ChatMessage = RippleClient.Message

internal fun ChatMessage.summary(context: Context) = when {
  isImage -> context.getString(R.string.media_image)
  isAudio -> context.getString(R.string.media_audio_time, audioTime(durationMs))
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
