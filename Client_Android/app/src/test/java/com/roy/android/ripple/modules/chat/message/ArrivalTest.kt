package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.modules.storage.ReadingPosition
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
  fun openingWithoutABookmarkAlwaysTargetsZeroEvenAfterAWindowReplacement() {
    val view = ChatViewport()
    view.open(null)
    assertNull(view.anchor(emptyList(), false))
    val cached = listOf(row(40), row(41))
    view.submit(emptyList(), cached)
    assertEquals(ChatAnchor(0, 0), view.anchor(cached, false))
    view.laidOut(false)
    val fresh = listOf(row(80), row(81), row(82))
    view.submit(cached, fresh)
    assertEquals(ChatAnchor(0, 0), view.anchor(fresh, false))
  }

  @Test
  fun partiallyVisibleNewestRowKeepsItsExactClipping() {
    val view = ChatViewport()
    val rows = listOf(row(1), row(2))
    assertEquals(false, atMessagePageEnd(0, 1812, 1980))
    view.open(ReadingPosition(2L, -168))
    assertEquals(ChatAnchor(0, -168), view.anchor(rows, false))
    assertEquals(ChatAnchor(1, -168), view.anchor(rows + row(3), false))
    assertEquals(true, atMessagePageEnd(0, 1812, 1812))
    assertEquals(false, atMessagePageEnd(1, 1812, 1812))
  }

  @Test
  fun reopeningWithKeyboardClosedPreservesTheDistanceToTheComposer() {
    val view = ChatViewport()
    val endWithKeyboard = 904
    val endWithoutKeyboard = 1812
    val bottom = 947
    assertEquals(false, atMessagePageEnd(0, endWithKeyboard, bottom))
    view.open(ReadingPosition(2L, endWithKeyboard - bottom))
    val anchor = requireNotNull(view.anchor(listOf(row(1), row(2)), false))
    assertEquals(1855, endWithoutKeyboard - anchor.offset)
    assertEquals(bottom, endWithKeyboard - anchor.offset)
    assertEquals(false, atMessagePageEnd(anchor.position, endWithoutKeyboard, endWithoutKeyboard - anchor.offset))
  }

  @Test
  fun savedBottomOffsetFollowsItsMessageAcrossNewerAndOlderPages() {
    val view = ChatViewport()
    view.open(ReadingPosition(23L, -119))
    val page = listOf(row(22), row(23), row(24))
    assertEquals(ChatAnchor(1, -119), view.anchor(page, true))
    assertEquals(ChatAnchor(1, -119), view.anchor(listOf(row(21)) + page, true))
    assertEquals(ChatAnchor(2, -119), view.anchor(page + row(25), false))
    view.laidOut(false)
    assertNull(view.restoring)
    assertNull(view.anchor(page + row(26), false))
  }

  @Test
  fun deletedBookmarkUsesANearbyServerRowWithoutReusingItsClipping() {
    val view = ChatViewport()
    view.open(ReadingPosition(23L, -739))
    val pending = Outbox().add(2, 1, "test").row
    assertNull(view.anchor(listOf(pending), false))
    assertEquals(ChatAnchor(2, 0), view.anchor(listOf(row(22), row(24), row(25), pending), false))
    assertEquals(ChatAnchor(1, 0), view.anchor(listOf(row(22), pending), false))
  }

  @Test
  fun existingOutboxRowsDoNotOverrideReadingHistoryOnOpen() {
    val view = ChatViewport()
    view.open(ReadingPosition(40L, -73))
    val pending = Outbox().add(2, 1, "test").row
    val rows = listOf(row(40), row(41), pending)
    assertEquals(false, view.submit(emptyList(), rows))
    assertEquals(ChatAnchor(2, -73), view.anchor(rows, true))
    view.browse()
    assertNull(view.anchor(rows, false))
  }

  @Test
  fun jumpWaitsForLatestPageAndAUserDragCancelsIt() {
    val view = ChatViewport()
    val page = listOf(row(40))
    view.open(null)
    assertNull(view.anchor(page, true))
    assertEquals(ChatAnchor(0, 0), view.anchor(page, false))
    view.browse()
    assertNull(view.anchor(page, false))
    view.open(null)
    assertEquals(ChatAnchor(0, 0), view.anchor(page, false))
  }

  @Test
  fun sendSurvivesCoalescedDiffAndReplacedHistory() {
    val view = ChatViewport()
    view.open(ReadingPosition(1L, -21))
    val item = Outbox().add(2, 1, "test")
    val submitted = listOf(row(1), item.row)
    val confirmed = listOf(row(200), row(201, 1, item.operation))
    assertEquals(true, view.submit(listOf(row(1)), submitted))
    assertEquals(ChatAnchor(0, 0), view.anchor(submitted, true))
    assertEquals(false, view.submit(submitted, confirmed))
    assertEquals(ChatAnchor(0, 0), view.anchor(confirmed, false))
    view.laidOut(false)
    assertEquals(ChatAnchor(0, 0), view.anchor(confirmed + row(202), false))
  }

  @Test
  fun dragOrFailureStopsFollowingAnUnconfirmedMessage() {
    val view = ChatViewport()
    val item = Outbox().add(2, 1, "test")
    val rows = listOf(item.row)
    view.submit(emptyList(), rows)
    view.browse()
    val echo = listOf(row(12, 1, item.operation))
    view.submit(rows, echo)
    assertNull(view.anchor(echo, false))
    view.submit(emptyList(), rows)
    view.laidOut(true)
    assertNull(view.anchor(rows, false))
  }
}
