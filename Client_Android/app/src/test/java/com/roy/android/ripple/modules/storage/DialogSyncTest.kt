package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.DialogReply
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DialogSyncTest {
  private val drafts = ChatDrafts()
  private val sync = drafts.dialogs

  @Test
  fun leavingFlushesOnceAndClearingQueuesImmediately() {
    var wakes = 0
    sync.changed = { ++wakes }
    drafts.edit(42, "A")
    drafts.edit(42, "AB")
    assertFalse(sync.hasWork)
    sync.flush(42)
    sync.flush(42)
    assertEquals(1, wakes)
    sync.merge(42, DialogSettings(revision = 1), "AB", sync[42])
    drafts.edit(42, "AB")
    assertFalse(sync.hasWork)
    drafts.edit(42, "")
    assertTrue(sync.hasWork)
    assertEquals("", drafts.text(42))
  }

  @Test
  fun delayedAcknowledgementPreservesNewKeystrokesAndOtherRemoteFlags() {
    drafts.edit(42, "A")
    sync.flush(42)
    val sent = sync[42]
    drafts.edit(42, "AB 🌊")
    sync.merge(42, DialogSettings(revision = 1), "A", sent)
    assertEquals("AB 🌊", drafts.text(42))
    assertTrue(sync.hasWork)
    sync.merge(42, DialogSettings(2, DialogReply.MUTED), "C")
    assertEquals("AB 🌊", drafts.text(42))
    assertTrue(sync[42].muted)
    sync.merge(42, DialogSettings(3, DialogReply.MUTED), "AB 🌊", sync[42])
    sync.merge(42, DialogSettings(1), "stale")
    assertFalse(sync.hasWork)
    assertEquals("AB 🌊", drafts.text(42))
  }

  @Test
  fun archivingUnpinsAndNewerActivityRestoresDismissedRow() {
    sync.set(42, DialogReply.PINNED, true)
    assertTrue(sync[42].pinned)
    sync.set(42, DialogReply.ARCHIVED, true)
    assertFalse(sync[42].pinned)
    assertTrue(sync[42].archived)
    sync.dismiss(42, 55)
    assertFalse(sync[42].archived)
    assertFalse(sync[42].visible(55))
    assertTrue(sync[42].visible(56))
    assertEquals(sync[42], DialogSettings.decode(sync[42].encode()))
  }

  @Test
  fun onlyPendingOrLegacyDraftsResumeAfterRestart() {
    sync.restore(mapOf(42 to DialogSettings(2)), emptySet())
    assertFalse(sync.hasWork)
    sync.restore(emptyMap(), setOf(-1))
    assertTrue(sync.hasWork)
    sync.clear()
    sync.restore(mapOf(42 to DialogSettings(2, dirty = DialogSettings.TEXT)), emptySet())
    assertTrue(sync.hasWork)
  }
}
