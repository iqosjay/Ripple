package com.roy.android.ripple.modules.notifications

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class InboxEventsTest {
  private val events = InboxEvents()
  private val notices = mutableListOf<Pair<Int, Boolean>>()
  private val cancelled = mutableListOf<Int>()
  private val incoming = InboxTip(5, 1, incoming = true, muted = false)

  private fun update(rooms: Map<Int, InboxTip>, foreground: Boolean = false) {
    events.update(rooms, foreground, { cancelled.add(it) }) { key, request -> notices.add(key to request) }
  }

  @Test
  fun initialHistoryReconnectAndReceiptsDoNotReplayAlerts() {
    update(mapOf(-7 to incoming))
    update(mapOf(-7 to incoming))
    update(mapOf(-7 to incoming.copy(unread = 3)))
    assertTrue(notices.isEmpty())
    val next = incoming.copy(message = 8)
    update(mapOf(-7 to next))
    update(mapOf(-7 to next))
    assertEquals(listOf(-7 to false), notices)
    update(mapOf(-7 to next.copy(unread = 0)))
    assertEquals(listOf(-7), cancelled)
  }

  @Test
  fun foregroundOwnMessagesAndMutedGroupsStayQuiet() {
    update(emptyMap())
    update(mapOf(7 to incoming), foreground = true)
    update(mapOf(7 to incoming, -7 to incoming.copy(muted = true, requests = 1)))
    update(mapOf(7 to incoming.copy(incoming = false, message = 6), -7 to incoming))
    assertTrue(notices.isEmpty())
    assertEquals(listOf(-7), cancelled)
  }

  @Test
  fun foregroundSyncPreservesUnreadBaselineAcrossRepeatedHomeTransitions() {
    update(mapOf(7 to incoming), foreground = true)
    update(mapOf(7 to incoming))
    val next = incoming.copy(message = 6, unread = 2)
    update(mapOf(7 to next))
    update(mapOf(7 to next), foreground = true)
    update(mapOf(7 to next))
    assertEquals(listOf(7 to false), notices)
    assertTrue(cancelled.isEmpty())

    val visible = next.copy(message = 7, unread = 3)
    update(mapOf(7 to visible), foreground = true)
    update(mapOf(7 to visible))
    update(mapOf(7 to visible.copy(message = 8, unread = 4)))
    assertEquals(listOf(7 to false, 7 to false), notices)
    assertTrue(cancelled.isEmpty())
  }

  @Test
  fun applicationsContactsAndPrivateMessagesHaveIndependentIdentities() {
    update(emptyMap())
    val request = InboxTip(0, 0, incoming = false, muted = false, requests = 1)
    val rooms = mapOf(-7 to request, 0 to request, 7 to incoming)
    update(rooms)
    update(rooms)
    assertEquals(listOf(-7 to true, 0 to true, 7 to false), notices)
    update(mapOf(7 to incoming))
    assertEquals(setOf(-7, 0), cancelled.toSet())
  }
}
