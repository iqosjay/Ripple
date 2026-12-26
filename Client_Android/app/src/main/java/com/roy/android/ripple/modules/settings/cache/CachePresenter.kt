package com.roy.android.ripple.modules.settings.cache

import com.roy.android.ripple.modules.storage.CacheKind
import com.roy.android.ripple.modules.storage.CacheSize
import com.roy.android.ripple.modules.storage.CacheSource
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

internal class CachePresenter(private val source: CacheSource) {
  private val sizes = mutableMapOf<CacheKind, CacheSize>()
  private val selected = mutableSetOf<CacheKind>()
  val ready get() = sizes.size == CacheKind.entries.size
  val selection get() = selected.toSet()

  suspend fun measure(onSize: (CacheKind, CacheSize) -> Unit) {
    sizes.clear()
    selected.clear()
    for (kind in CacheKind.entries) {
      val size = source.size(kind)
      currentCoroutineContext().ensureActive()
      sizes[kind] = size
      if (!size.empty) {
        selected.add(kind)
      }
      onSize(kind, size)
    }
  }

  fun toggle(kind: CacheKind) {
    if (ready && !sizes.getValue(kind).empty && !selected.remove(kind)) {
      selected.add(kind)
    }
  }

  suspend fun clear(confirmed: Set<CacheKind>) {
    require(ready && confirmed.isNotEmpty() && selected == confirmed)
    source.clear(confirmed)
    selected.clear()
    sizes.clear()
  }
}
