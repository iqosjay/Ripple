package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.modules.chat.message.ChatMessage

// Codes are persisted, so the order of the legend can change independently.
internal enum class CacheKind(val code: Long) {
  AUDIO(1), IMAGE(2), VIDEO(3), FILE(4), MESSAGES(5)
}

internal val ChatMessage.cacheKind: CacheKind
  get() = when {
    isAudio             -> CacheKind.AUDIO
    isImage             -> CacheKind.IMAGE
    isVideo             -> CacheKind.VIDEO
    idFile.isNotEmpty() -> CacheKind.FILE
    else                -> CacheKind.MESSAGES
  }

internal data class CacheSize(val stored: Long = 0L, val memory: Long = 0L) {
  val empty get() = 0L == stored && 0L == memory
}

internal interface CacheSource {
  suspend fun size(kind: CacheKind): CacheSize
  suspend fun clear(kinds: Set<CacheKind>)
}
