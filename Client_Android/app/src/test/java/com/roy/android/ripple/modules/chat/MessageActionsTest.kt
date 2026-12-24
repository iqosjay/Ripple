package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MessageActionsTest {
  private fun row(id: Long, sender: Int = 1002, read: Boolean = false) =
    ChatMessage(id, 100L + id, sender, byteArrayOf(65), null, 0, 0, 0, 0L, null, null, read)

  @Test
  fun onlyExplicitlyVisibleIncomingIdsAreRead() {
    val rows = listOf(row(1), row(3, 1001), row(4, read = true), row(7), row(9))
    val state = ChatState(1001, rows, sequence = 820L)
    val actions = MessageActions()
    assertEquals(3, rows.unreadCount(state.userId))
    assertTrue(actions.queueRead(state, listOf(1, 3, 4, 5, 9)))
    assertFalse(actions.queueRead(state, listOf(1, 9)))
    assertArrayEquals(longArrayOf(1, 9), actions.readBatch())
    val updated = listOf(rows[0].asRead(), rows[1], rows[2], rows[3])
    actions.reconcile(updated)
    assertFalse(actions.hasReads)
    assertEquals(1, updated.unreadCount(state.userId))
  }

  @Test
  fun batchingPreservesLaterRowsAndRetries() {
    val rows = (1L..300L).map { row(it) }
    val actions = MessageActions()
    actions.queueRead(ChatState(1001, rows), rows.map { it.id })
    val batch = actions.readBatch()
    assertEquals(DemoClient.MAX_MESSAGE_IDS, batch.size)
    assertArrayEquals(batch, actions.readBatch())
    actions.finishReads(batch)
    assertArrayEquals((257L..300L).toList().toLongArray(), actions.readBatch())
    actions.clear()
    assertFalse(actions.hasReads)
  }

  @Test
  fun aMissingRowDoesNotStarveOtherReceiptsOrSpinOnOneId() {
    val actions = MessageActions()
    val unread = ChatState(1001, listOf(row(2), row(5)), unread = 2)
    assertEquals(0, unread.copy(messageEvents = false).visibleUnread)
    assertEquals(2, unread.copy(messageEvents = true).visibleUnread)
    actions.queueRead(unread, listOf(2, 5))
    actions.missingRead(actions.readBatch())
    assertArrayEquals(longArrayOf(2), actions.readBatch())
    actions.missingRead(actions.readBatch())
    assertArrayEquals(longArrayOf(5), actions.readBatch())
  }

  @Test
  fun deletionChecksOwnershipAndWithdrawsPendingRead() {
    val state = ChatState(1001, listOf(row(5), row(8, 1001)))
    val actions = MessageActions()
    assertTrue(actions.queueRead(state, listOf(5)))
    assertFalse(actions.queueDelete(state, 6, false))
    assertFalse(actions.queueDelete(state, 5, true))
    assertTrue(actions.queueDelete(state, 5, false))
    assertFalse(actions.hasReads)
    assertFalse(actions.queueDelete(state, 5, false))
    assertFalse(actions.queueRead(state, listOf(5)))
    assertTrue(actions.queueDelete(state, 8, true))
    actions.finishDelete(5)
    assertTrue(actions.queueDelete(state, 5, false))
  }

  @Test
  fun partialBubblesMustBeReadableEvenForOversizedMessages() {
    assertFalse(readableArea(1, 52, 700))
    assertFalse(readableArea(25, 52, 700))
    assertTrue(readableArea(26, 52, 700))
    assertTrue(readableArea(350, 2000, 700))
    assertFalse(readableArea(0, 52, 0))
  }
}
