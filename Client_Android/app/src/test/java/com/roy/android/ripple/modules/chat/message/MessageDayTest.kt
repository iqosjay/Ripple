package com.roy.android.ripple.modules.chat.message

import java.time.Instant
import java.util.TimeZone
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MessageDayTest {
  private fun day(instant: String, zone: String) = messageDay(Instant.parse(instant).toEpochMilli(), TimeZone.getTimeZone(zone))

  @Test
  fun splitsAtLocalMidnightInsteadOfUtcMidnight() {
    val zone = "Asia/Shanghai"
    assertNotEquals(day("2026-12-25T15:59:59Z", zone), day("2026-12-25T16:00:00Z", zone))
    assertEquals(day("2026-12-25T23:59:59Z", zone), day("2026-12-26T00:00:00Z", zone))
  }

  @Test
  fun usesEachMessagesOffsetOnShortAndLongDays() {
    val zone = "America/New_York"
    assertEquals(day("2026-03-08T05:00:00Z", zone), day("2026-03-09T03:59:59Z", zone))
    assertEquals(day("2026-11-01T04:00:00Z", zone), day("2026-11-02T04:59:59Z", zone))
  }

  private fun row(id: Long, time: Long, sender: Int = 7) = ChatMessage(id, time, sender, null, null, 0, 0, 0L, 0L, null, null, false)

  @Test
  fun timestampsFollowTheLastConsecutiveBubble() {
    val zone = TimeZone.getTimeZone("UTC")
    val first = row(10, 1000)
    val second = row(11, 301000)
    val third = row(12, 601000)
    assertTrue(showMessageTime(first, null, zone))
    assertFalse(showMessageTime(first, second, zone))
    assertFalse(showMessageTime(second, third, zone))
    assertTrue(showMessageTime(third, null, zone))
    assertTrue(showMessageTime(first, third, zone))
    assertTrue(showMessageTime(first, row(13, 301001), zone))
    assertTrue(showMessageTime(first, row(14, 1000, 8), zone))
    assertTrue(showMessageTime(first, row(15, 900), zone))
  }

  @Test
  fun aReturnAnchorRequiresTheExactMessageSenderAndVisibleFooter() {
    val zone = TimeZone.getTimeZone("UTC")
    val first = row(10, 1000)
    val second = row(11, 2000, sender = 8)
    val other = row(12, 3000)
    val anchor = SenderAnchor(first.id, first.sender)
    assertEquals(2, anchor.position(listOf(first, second, other), zone))
    assertEquals(0, anchor.position(listOf(first), zone))
    assertEquals(null, anchor.position(listOf(second, other), zone))
    assertEquals(null, anchor.position(listOf(first, other), zone))
    assertEquals(null, anchor.position(listOf(row(10, 1000, 8)), zone))
    assertEquals(null, anchor.position(emptyList(), zone))
    assertEquals(1, anchor.position(listOf(first, row(-1, 4000, 8)), zone))
  }

  @Test
  fun separatesConsecutiveBubblesAtLocalMidnight() {
    val zone = TimeZone.getTimeZone("Asia/Shanghai")
    val midnight = Instant.parse("2026-12-25T16:00:00Z").toEpochMilli()
    assertTrue(showMessageTime(row(1, midnight - 1), row(2, midnight), zone))
  }
}
