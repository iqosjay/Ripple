package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.DirectSync
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OutboxTest {
  private val box = Outbox()
  private val direct = DirectSync({}, { 0L }, outbox = box) {}
  private val text = "identical"

  private fun confirmed(item: Outgoing, id: Long, sender: Int = 1, delivered: Boolean = false) = ChatMessage(
    id, 1000L, sender, text.toByteArray(), null, 0, 0, 0, 0, null, null, false, delivered, item.operation
  )

  private fun delivery(item: Outgoing, state: Int, id: Long = 0) =
    DeliveryReply.Record(item.room, state, 0, item.operation, confirmed(item, id))

  @Test
  fun admittedDoesNotBecomeSentAndAnEarlierEchoWins() = runBlocking {
    direct.select(2)
    direct.edit(2, text)
    direct.send(2, 1)
    val local = box.rows(2, emptyList()).single()
    val item = checkNotNull(box.find(2, local))
    direct.synchronize(false) { call ->
      DirectReply().apply {
        this.status = RippleClient.OK
        this.accepted = DirectReply.SEND == call.method
      }
    }
    assertFalse(direct.sending)
    assertEquals(SendStatus.ACCEPTED, box.status(2, local))
    assertEquals(SendStatus.ACCEPTED, box.previews()[2]?.status)
    assertTrue(box.pendingAcknowledgments().isEmpty())
    val echo = confirmed(item, 17)
    box.reconcile(2, listOf(echo))
    assertTrue(box.previews().isEmpty())
    val admitted = delivery(item, DeliveryReply.ACCEPTED)
    val sent = delivery(item, DeliveryReply.SENT, 17)
    box.restore(listOf(admitted, sent), emptySet(), direct::removed)
    assertEquals(listOf(echo), box.rows(2, listOf(echo)))
    assertTrue(box.pendingAcknowledgments().isEmpty())
    box.restore(listOf(sent), setOf(echo.clientId), direct::removed)
    assertArrayEquals(item.operation, box.pendingAcknowledgments()[echo.clientId])
  }

  @Test
  fun ambiguousSubmissionIsOwnedByTheJournalAndKeepsItsOperation() = runBlocking {
    direct.select(2)
    direct.edit(2, text)
    direct.send(2, 1)
    val local = box.rows(2, emptyList()).single()
    val item = checkNotNull(box.find(2, local))
    direct.synchronize(false) { call ->
      DirectReply().apply {
        this.status = if (DirectReply.SEND == call.method) { RippleClient.PENDING } else { RippleClient.OK }
      }
    }
    assertFalse(direct.sending)
    assertEquals(SendStatus.SENDING, box.status(2, local))
    assertFalse(box.canRetry(2, local))
    val restart = Outbox()
    val admitted = delivery(item, DeliveryReply.ACCEPTED)
    restart.restore(listOf(admitted), emptySet(), direct::removed)
    val restored = restart.rows(2, emptyList()).single()
    assertEquals(local.clientId, restored.clientId)
    assertEquals(text, restored.text)
    assertTrue(0 > restored.id)
    restart.restore(listOf(delivery(item, DeliveryReply.SENT, 11)), emptySet(), direct::removed)
    restart.restore(listOf(admitted), emptySet(), direct::removed)
    assertEquals(SendStatus.SENT, restart.status(2, restored))
    assertEquals(restored.id, restart.rows(2, emptyList()).single().id)
  }

  @Test
  fun deletionBeforeTheResultSuppressesRestorationEvenWithoutAnEcho() {
    val item = box.add(2, 1, text)
    direct.withdraw(mapOf(2 to setOf(42L)))
    val sent = delivery(item, DeliveryReply.SENT, 42)
    box.restore(listOf(sent), emptySet(), direct::removed)
    assertTrue(box.rows(2, emptyList()).isEmpty())
    assertArrayEquals(item.operation, box.pendingAcknowledgments()[item.row.clientId])
    val restart = Outbox()
    val withdrawn = DeliveryReply.Record(2, DeliveryReply.SENT, 0, item.operation, null)
    restart.restore(listOf(withdrawn), emptySet(), direct::removed)
    assertTrue(restart.rows(2, emptyList()).isEmpty())
    assertEquals(1, restart.pendingAcknowledgments().size)
  }

  @Test
  fun finalFailureRequiresANewIdAndMissingMediaRequiresReselection() {
    val item = box.add(2, 1, text)
    val terminal = delivery(item, DeliveryReply.FAILED)
    box.restore(listOf(terminal), emptySet(), direct::removed)
    val failed = box.rows(2, emptyList()).single()
    val retry = checkNotNull(box.retry(2, failed))
    assertFalse(item.operation.contentEquals(retry.operation))
    assertArrayEquals(item.operation, box.pendingAcknowledgments()[failed.clientId])
    box.restore(listOf(terminal), emptySet(), direct::removed)
    assertEquals(retry.row.clientId, box.rows(2, emptyList()).single().clientId)
    val restart = Outbox()
    val photo = ChatMessage(0, 10L, 1, null, "image/jpeg".toByteArray(), 2, 2, 0, 4, null, null, false, false, item.operation)
    val upload = DeliveryReply.Record(2, DeliveryReply.FAILED, 12, item.operation, photo)
    restart.restore(listOf(upload), emptySet(), direct::removed)
    val lost = restart.rows(2, emptyList()).single()
    assertNull(restart.retry(2, lost))
    assertTrue(restart.dismiss(2, lost))
    assertTrue(restart.rows(2, emptyList()).isEmpty())
  }

  @Test
  fun sameTextFromOtherSendersAndRoomsCannotConsumePendingBubble() {
    val first = box.add(2, 1, text)
    val second = box.add(2, 1, text)
    val shared = box.add(-2, 1, text)
    val echo = confirmed(first, 5)
    box.reconcile(2, listOf(confirmed(first, 1, sender = 2), confirmed(shared, 2)))
    assertEquals(2, box.rows(2, emptyList()).size)
    assertEquals(1, box.rows(-2, emptyList()).size)
    box.reconcile(2, listOf(echo))
    box.reconcile(2, listOf(echo))
    val rows = box.rows(2, listOf(echo))
    assertEquals(2, rows.size)
    assertEquals(second.row, rows.message(second.row.id))
    assertEquals(echo, rows.message(5))
    assertEquals(first.row.clientId, echo.clientId)
    assertNull(box.find(2, first.row))
    assertEquals(SendStatus.SENT, box.status(2, echo))
    val delivered = confirmed(first, 5, delivered = true)
    assertFalse(echo.sameContent(delivered))
    assertEquals(SendStatus.DELIVERED, box.status(2, delivered))
    assertEquals(SendStatus.READ, box.status(2, delivered.asRead()))
    box.discardRoom(-2)
    assertTrue(box.rows(-2, emptyList()).isEmpty())
    box.clear()
    assertTrue(box.rows(2, emptyList()).isEmpty())
  }

  @Test
  fun openPreviewFollowsOnlyItsOwnAcknowledgementAndClosesOnDeletion() {
    val upload = box.add(2, 1, text)
    val other = box.add(2, 1, text)
    val echo = confirmed(upload, 13)
    val unrelated = listOf(confirmed(upload, 3, sender = 2), confirmed(other, 12))
    assertEquals(upload.row, listOf(upload.row).previewMessage(upload.row))
    assertNull(unrelated.previewMessage(upload.row))
    assertEquals(echo, (unrelated + echo).previewMessage(upload.row))
    assertNull(listOf(confirmed(upload, 14)).previewMessage(echo))
    assertNull(emptyList<ChatMessage>().previewMessage(echo))
  }

  @Test
  fun failedSendRetriesTheSameOperationWithoutLosingNextDraft() = runBlocking {
    direct.select(2)
    direct.edit(2, text)
    direct.send(2, 1)
    assertTrue(direct.draft(2).isEmpty())
    val pending = box.rows(2, direct.messages).single()
    val item = checkNotNull(box.find(2, pending))
    assertEquals(SendStatus.SENDING, box.status(2, pending))
    direct.edit(2, text)
    direct.synchronize(false) {
      DirectReply().apply { this.status = if (DirectReply.SEND == it.method) { RippleClient.UNAVAILABLE } else { RippleClient.OK } }
    }
    val failed = box.rows(2, direct.messages).single()
    assertEquals(SendStatus.FAILED, box.status(2, failed))
    direct.send(2, 1, failed)
    assertNull(box.retry(2, failed))
    assertEquals(pending.id, box.rows(2, direct.messages).single().id)
    direct.synchronize(false) { command ->
      val reply = DirectReply().apply { this.status = RippleClient.OK }
      if (DirectReply.SEND == command.method) {
        assertArrayEquals(item.operation, command.operation)
      } else if (DirectReply.HISTORY == command.method) {
        reply.messages.add(confirmed(item, 42))
      }
      reply
    }
    assertEquals(text, direct.draft(2))
    assertEquals(42L, box.rows(2, direct.messages).single().id)
  }

  @Test
  fun repeatedTransportFailuresExposeRetryAndLateAcknowledgementStillWins() = runBlocking {
    direct.select(2)
    direct.edit(2, text)
    direct.send(2, 1)
    val local = box.rows(2, emptyList()).single()
    val item = checkNotNull(box.find(2, local))
    repeat(2) {
      direct.synchronize(false) { DirectReply().apply { this.status = RippleClient.TIMEOUT } }
    }
    assertFalse(direct.sending)
    assertTrue(box.canRetry(2, local))
    direct.select(3)
    assertTrue(box.rows(3, direct.messages).isEmpty())
    val echo = confirmed(item, 6)
    box.reconcile(2, listOf(echo))
    assertNull(box.retry(2, local))
    assertEquals(listOf(echo), box.rows(2, listOf(echo)))
  }
}
