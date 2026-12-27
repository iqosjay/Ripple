package com.roy.android.ripple.modules.chat.message

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ArrivalTest {
  private fun row(id: Long, sender: Int = 2, operation: ByteArray? = null) = ChatMessage(
    id, 1000L, sender, byteArrayOf(32), null, 0, 0, 0, 0, null, null, false, false, operation
  )

  @Test
  fun animateOnlyNewTailRows() {
    val one = listOf(row(1))
    val two = listOf(row(2))
    assertNull(arrivalStart(emptyList(), one, false))
    assertEquals(0, arrivalStart(emptyList(), one, true))
    assertNull(arrivalStart(two, one + two, false))
    assertNull(arrivalStart(one + two, one, false))
    assertEquals(1, arrivalStart(one + two, two + listOf(row(3), row(4)), false))
  }

  @Test
  fun pendingAndAcknowledgedShareAnEntrance() {
    val item = Outbox().add(2, 1, "test")
    val pending = listOf(item.row)
    assertEquals(0, arrivalStart(emptyList(), pending, false))
    assertNull(arrivalStart(pending, listOf(row(5, 1, item.operation)), false))
  }

  @Test
  fun sendSurvivesCoalescedDiffAndReplacedHistory() {
    val send = SendFollow()
    val pending = Outbox().add(2, 1, "test")
    val submitted = listOf(row(1), pending.row)
    val confirmed = listOf(row(200), row(201, 1, pending.operation))
    assertEquals(true, send.submit(listOf(row(1)), submitted))
    assertEquals(false, send.submit(submitted, confirmed))
    assertEquals(true, send.active)
    send.laidOut(confirmed, false)
    assertEquals(false, send.active)
  }

  @Test
  fun lateReceiptAndTemporaryLossOfTheTailKeepTheBottomUntilDrag() {
    val send = SendFollow()
    val item = Outbox().add(2, 1, "test")
    val pending = listOf(row(4), item.row)
    val acknowledged = listOf(row(4), row(5, 1, item.operation))
    val delivered = listOf(row(3), row(4), row(5, 1, item.operation))
    send.submit(emptyList(), pending)
    send.laidOut(pending, false)
    send.submit(pending, acknowledged)
    assertEquals(true, send.locateMissing())
    assertEquals(false, send.locateMissing())
    assertEquals(true, send.active)
    send.laidOut(acknowledged, false)
    assertEquals(false, send.active)
    assertEquals(true, send.pinned)
    send.submit(acknowledged, delivered)
    assertEquals(true, send.locateMissing())
    send.laidOut(delivered, false)
    assertEquals(true, send.pinned)
    send.cancel()
    send.submit(delivered, delivered + row(6))
    assertEquals(false, send.pinned)
    assertEquals(false, send.locateMissing())
  }

  @Test
  fun clearingHistoryOrFailingASendReleasesTheEnd() {
    val send = SendFollow()
    val pending = listOf(Outbox().add(2, 1, "test").row)
    send.submit(emptyList(), pending)
    send.laidOut(pending, true)
    assertEquals(false, send.pinned)
    send.submit(emptyList(), pending)
    send.submit(pending, emptyList())
    assertEquals(false, send.pinned)
  }

  @Test
  fun dragOrFailureStopsFollowingAnUnconfirmedMessage() {
    val send = SendFollow()
    val pending = Outbox().add(2, 1, "test")
    val rows = listOf(pending.row)
    send.submit(emptyList(), rows)
    send.laidOut(rows, false)
    assertEquals(true, send.active)
    send.cancel()
    send.submit(rows, listOf(row(12, 1, pending.operation)))
    assertEquals(false, send.active)
    send.submit(emptyList(), rows)
    send.laidOut(rows, true)
    assertEquals(false, send.active)
  }
}
