package com.roy.android.ripple.modules.settings.cache

import com.roy.android.ripple.modules.storage.CacheKind
import com.roy.android.ripple.modules.storage.CacheSize
import com.roy.android.ripple.modules.storage.CacheSource
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CachePresenterTest {
  @Test
  fun measuresIncrementallyAndClearsOnlyTheConfirmedSelection() = runBlocking {
    var cleared = emptySet<CacheKind>()
    val presenter = CachePresenter(object : CacheSource {
      override suspend fun size(kind: CacheKind) = when (kind) {
        CacheKind.AUDIO -> CacheSize(100L)
        CacheKind.IMAGE -> CacheSize(memory = 260L)
        else            -> CacheSize()
      }

      override suspend fun clear(kinds: Set<CacheKind>) {
        cleared = kinds
      }
    })
    val updates = mutableListOf<CacheKind>()
    presenter.measure { kind, _ -> updates.add(kind) }
    assertEquals(CacheKind.entries, updates)
    presenter.toggle(CacheKind.VIDEO)
    val original = presenter.selection
    assertEquals(setOf(CacheKind.AUDIO, CacheKind.IMAGE), original)
    presenter.toggle(CacheKind.IMAGE)
    assertTrue(runCatching { presenter.clear(original) }.isFailure)
    assertTrue(cleared.isEmpty())
    presenter.clear(presenter.selection)
    assertEquals(setOf(CacheKind.AUDIO), cleared)
    assertFalse(presenter.ready)
  }
}
