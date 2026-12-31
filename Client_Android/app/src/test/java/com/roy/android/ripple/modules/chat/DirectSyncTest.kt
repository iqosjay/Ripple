package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DirectSyncTest {
  private val sync = DirectSync({}, { 0L }) {}

  private fun success(vararg rows: ChatMessage) = DirectReply().apply {
    this.status = RippleClient.OK
    this.messages.addAll(rows)
  }

  private fun row(id: Long, sender: Int = 2, read: Boolean = false) =
    ChatMessage(id, 1L, sender, byteArrayOf(65), null, 0, 0, 0L, 0L, null, null, read)

  @Test
  fun reconnectedCoreTakesOverTheExactQueuedOperation() = runBlocking {
    sync.select(2)
    sync.edit(2, "message")
    sync.send(2, 1)
    var id = byteArrayOf()
    sync.synchronize(false) {
      id = it.operation
      DirectReply().apply { this.status = RippleClient.IO_ERROR }
    }
    assertTrue(sync.sending)
    sync.restoreDeliveries(listOf(DeliveryReply.Record(3, DeliveryReply.ACCEPTED, 0, id, row(0))))
    assertTrue(sync.sending)
    sync.restoreDeliveries(listOf(DeliveryReply.Record(2, DeliveryReply.ACCEPTED, 0, id, row(0))))
    assertFalse(sync.sending)
    sync.synchronize(true) {
      assertTrue(DirectReply.SEND != it.method)
      success()
    }
    assertFalse(sync.hasWork)
  }

  @Test
  fun parkedAndLiveWindowsNeverResurrectDeletedRows() = runBlocking {
    sync.select(2)
    sync.synchronize(true) { success(row(7), row(8)) }
    sync.select(3)
    sync.withdraw(mapOf(2 to setOf(8L)))
    sync.select(2)
    assertTrue(sync.messages.isEmpty())
    sync.synchronize(true) {
      success(row(7), row(8)).apply { this.dialogs.add(DirectReply.Dialog(2, 8L, 0, row(8))) }
    }
    assertEquals(listOf(7L), sync.messages.map { it.id })
    assertEquals(null, sync.dialogs[2]?.last)
    sync.select(3)
    sync.synchronize(true) { success(row(8, 3)) }
    assertEquals(8L, sync.messages.single().id)
  }

  @Test
  fun clearingBothSidesRetriesTheSameBoundedRequest() = runBlocking {
    val completed = mutableListOf<Boolean>()
    sync.clearPrivateHistory(2, 51L) { completed.add(it) }
    var operation = byteArrayOf()
    val first = sync.synchronize(false) {
      assertEquals(DirectReply.CLEAR_PRIVATE_HISTORY, it.method)
      assertTrue(it.everyone)
      assertArrayEquals(longArrayOf(51L), it.ids)
      operation = it.operation.copyOf()
      DirectReply().apply { this.status = RippleClient.TIMEOUT }
    }
    assertEquals(RippleClient.TIMEOUT, first)
    assertTrue(completed.isEmpty())
    assertEquals(16, operation.size)
    sync.synchronize(false) {
      if (DirectReply.CLEAR_PRIVATE_HISTORY == it.method) {
        assertArrayEquals(longArrayOf(51L), it.ids)
        assertArrayEquals(operation, it.operation)
      }
      success()
    }
    assertEquals(listOf(true), completed)
  }

  @Test
  fun aGroupOrMissingCutoffCannotClearHistoryAndDenialIsNotAnAcknowledgement() = runBlocking {
    val results = mutableListOf<Boolean>()
    sync.clearPrivateHistory(-2, 10L) { results.add(it) }
    sync.clearPrivateHistory(2, 0L) { results.add(it) }
    assertFalse(sync.hasWork)
    sync.clearPrivateHistory(2, 10L) { results.add(it) }
    sync.synchronize(false) {
      if (DirectReply.CLEAR_PRIVATE_HISTORY == it.method) {
        DirectReply().apply { this.status = RippleClient.PERMISSION_DENIED }
      } else {
        success()
      }
    }
    assertEquals(listOf(false), results)
  }

  @Test
  fun retryKeepsSendIdAndPreservesLaterDraft() = runBlocking {
    sync.select(2)
    sync.edit(2, "a\r\nb")
    sync.send(2, 1)
    var operation = byteArrayOf()
    val result = sync.synchronize(false) {
      assertEquals(DirectReply.SEND, it.method)
      assertEquals("a\nb", it.text)
      operation = it.operation.copyOf()
      DirectReply().apply { this.status = RippleClient.TIMEOUT }
    }
    assertEquals(RippleClient.TIMEOUT, result)
    assertTrue(sync.sending)
    assertEquals(16, operation.size)
    sync.edit(2, "next")
    sync.synchronize(false) {
      if (DirectReply.SEND == it.method) {
        assertArrayEquals(operation, it.operation)
      }
      success()
    }
    assertFalse(sync.sending)
    assertEquals("next", sync.draft(2))
  }

  @Test
  fun switchingContactsDiscardsLateHistoryAndKeepsSeparateDrafts() = runBlocking {
    sync.select(2)
    sync.edit(2, "first")
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        sync.select(3)
        sync.edit(3, "second")
        success(row(1))
      } else {
        success()
      }
    }
    assertTrue(sync.messages.isEmpty())
    assertTrue(sync.hasWork)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertEquals(3, it.peer)
        success(row(1, 3))
      } else {
        success()
      }
    }
    assertEquals(3, sync.messages.single().sender)
    assertEquals("first", sync.draft(2))
    assertEquals("second", sync.draft(3))
  }

  @Test
  fun reopeningAtLatestRejectsACachedWindowWithNewerMessages() = runBlocking {
    sync.select(2, 41L)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertEquals(41L, it.around)
        success(row(40), row(41)).apply { this.hasNewer = true }
      } else {
        success()
      }
    }
    sync.select(0)
    sync.select(2, 41L)
    assertTrue(sync.newer)
    assertEquals(41L, sync.messages.last().id)
    sync.select(0)
    sync.select(2)
    assertTrue(sync.messages.isEmpty())
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertEquals(0L, it.around)
        success(row(80), row(81))
      } else {
        success()
      }
    }
    sync.select(0)
    sync.select(2)
    assertFalse(sync.newer)
    assertEquals(81L, sync.messages.last().id)
  }

  @Test
  fun theInboxCanAdvanceWhileTheConversationIsClosed() = runBlocking {
    sync.select(2)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) { success(row(41)) } else { success() }
    }
    sync.select(0)
    val inbox = success().apply { this.dialogs.add(DirectReply.Dialog(2, 2L, 0, row(42))) }
    sync.synchronize(true) { inbox }
    sync.select(2)
    assertTrue(sync.messages.isEmpty())
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) { success(row(41), row(42)) } else { inbox }
    }
    assertEquals(42L, sync.messages.last().id)
  }

  @Test
  fun loadingOlderRowsCannotConsumeTheRevisionOfANewArrival() = runBlocking {
    sync.select(2)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        success(row(41)).apply { this.cursor = byteArrayOf(41) }
      } else {
        success().apply { this.dialogs.add(DirectReply.Dialog(2, 1L, 0, row(41))) }
      }
    }
    sync.earlier()
    val inbox = success().apply { this.dialogs.add(DirectReply.Dialog(2, 2L, 0, row(42))) }
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertArrayEquals(byteArrayOf(41), it.cursor)
        success(row(40))
      } else {
        inbox
      }
    }
    assertTrue(sync.hasWork)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertTrue(it.cursor.isEmpty())
        assertEquals(0L, it.around)
        success(row(41), row(42))
      } else {
        inbox
      }
    }
    assertEquals(42L, sync.messages.last().id)
    assertFalse(sync.hasWork)
  }

  @Test
  fun reachingBottomDuringARefreshRejectsTheLateHistoricalWindow() = runBlocking {
    sync.select(2)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) { success(row(40), row(41)) } else { success() }
    }
    sync.anchor = 40L
    val update = success().apply { this.dialogs.add(DirectReply.Dialog(2, 2L, 0, row(82))) }
    sync.synchronize(true) {
      if (DirectReply.HISTORY == it.method) {
        assertEquals(40L, it.around)
        sync.anchor = 0L
        success(row(39), row(40)).apply { this.hasNewer = true }
      } else {
        update
      }
    }
    assertTrue(sync.hasWork)
    assertEquals(41L, sync.messages.last().id)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertEquals(0L, it.around)
        success(row(81), row(82))
      } else {
        update
      }
    }
    assertFalse(sync.newer)
    assertEquals(82L, sync.messages.last().id)
  }

  @Test
  fun readReceiptOnlyCoversVisibleNewIncomingMessagesOnce() = runBlocking {
    sync.select(2)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        success(row(1, 1), row(2), row(3, read = true), row(4))
      } else {
        success()
      }
    }
    repeat(2) {
      sync.visible(2, listOf(1L, 2L, 3L))
    }
    val sent = mutableListOf<Long>()
    sync.synchronize(false) {
      if (DirectReply.READ == it.method) {
        sent.addAll(it.ids.asList())
      }
      success()
    }
    assertEquals(listOf(2L), sent)
    assertFalse(sync.hasWork)
  }

  @Test
  fun historyIsPrependedInOrderAndRejectsRepeatedCursor() = runBlocking {
    sync.select(2)
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        success(row(3), row(4)).apply { this.cursor = byteArrayOf(3) }
      } else {
        success()
      }
    }
    assertTrue(sync.canLoad)
    sync.earlier()
    sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        assertArrayEquals(byteArrayOf(3), it.cursor)
        success(row(2)).apply { this.cursor = byteArrayOf(2) }
      } else {
        success()
      }
    }
    sync.earlier()
    val result = sync.synchronize(false) {
      if (DirectReply.HISTORY == it.method) {
        success(row(1)).apply { this.cursor = byteArrayOf(2) }
      } else {
        success()
      }
    }
    assertEquals(RippleClient.PROTOCOL_ERROR, result)
    assertEquals(listOf(2L, 3L, 4L), sync.messages.map { it.id })
  }

  @Test
  fun onlyConfirmedDeletePurgesTheOriginalPeerEvenIfRefreshFails() = runBlocking {
    val removed = mutableListOf<Pair<Int, Long>>()
    val direct = DirectSync({}, { 0L }, { peer, id -> removed.add(peer to id) }) {}
    direct.select(2)
    direct.synchronize(true) {
      if (DirectReply.HISTORY == it.method) { success(row(1), row(2)) } else { success() }
    }
    val first = direct.messages.first()
    direct.delete(2, 2L, false)
    direct.synchronize(false) {
      when (it.method) {
        DirectReply.DELETE  -> DirectReply().apply { this.status = RippleClient.PERMISSION_DENIED }
        DirectReply.HISTORY -> success(row(1), row(2))
        else                -> success()
      }
    }
    assertTrue(removed.isEmpty())
    assertTrue(first === direct.messages.first())
    direct.delete(2, 2L, true)
    direct.synchronize(false) {
      if (DirectReply.DELETE == it.method) { success() } else { DirectReply().apply { this.status = RippleClient.TIMEOUT } }
    }
    assertEquals(listOf(2 to 2L), removed)
    assertEquals(listOf(1L), direct.messages.map { it.id })
  }
}
