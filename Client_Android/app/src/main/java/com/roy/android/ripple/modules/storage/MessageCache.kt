package com.roy.android.ripple.modules.storage

import android.graphics.Bitmap
import android.util.LruCache
import com.roy.android.ripple.modules.chat.message.ChatMessage

// Only the encrypted payloads count towards disk usage. Keep decoded preview allocations separate.
internal class MessageCache(private val history: ChatHistory) : CacheSource {
  private class Preview(val bitmap: Bitmap, val kind: CacheKind)
  private val previews = object : LruCache<Pair<Int, Long>, Preview>(8 * 1024 * 1024) {
    override fun sizeOf(key: Pair<Int, Long>, value: Preview) = value.bitmap.allocationByteCount
  }

  fun thumbnail(peer: Int, id: Long) = previews.get(peer to id)?.bitmap

  fun remember(peer: Int, row: ChatMessage, bitmap: Bitmap) {
    previews.put(peer to row.id, Preview(bitmap, row.cacheKind))
  }

  fun forget(peer: Int, id: Long) {
    previews.remove(peer to id)
    history.removeAttachment(peer, id)
  }

  fun retain(keep: (Int, Long) -> Boolean) {
    for (key in previews.snapshot().keys) {
      if (!keep(key.first, key.second)) {
        previews.remove(key)
      }
    }
  }

  fun release() = previews.evictAll()

  override suspend fun size(kind: CacheKind): CacheSize {
    val stored = history.storedBytes(kind)
    val memory = previews.snapshot().values.sumOf {
      if (kind == it.kind) { it.bitmap.allocationByteCount.toLong() } else { 0L }
    }
    return CacheSize(stored, memory)
  }

  override suspend fun clear(kinds: Set<CacheKind>) {
    if (kinds.isEmpty()) {
      return
    }
    history.clearCache(kinds)
    for ((key, preview) in previews.snapshot()) {
      if (preview.kind in kinds) {
        previews.remove(key)
      }
    }
  }
}
