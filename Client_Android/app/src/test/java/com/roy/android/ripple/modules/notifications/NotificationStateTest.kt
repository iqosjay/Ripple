package com.roy.android.ripple.modules.notifications

import com.roy.android.ripple.modules.group.GroupJoinRequest
import com.roy.android.ripple.modules.group.GroupThread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NotificationStateTest {
  private val friend = Notice.friend(7, 12, "A", NoticeStatus.INCOMING)
  private val outgoing = Notice.friend(8, 13, "B", NoticeStatus.WAITING)
  private val group = Notice.group(GroupThread(4, 10, "Group"), GroupJoinRequest(7, 13, "B"), NoticeStatus.INCOMING)
  private val ticket = SecurityNotice("7", "Device", "", true, 0, 100, true)

  @Test
  fun categoriesAreIndependentAndViewedPendingItemsLeaveADot() {
    val events = listOf(friend, outgoing, group, Notice.security(ticket))
    var saved = emptySet<String>()
    val center = NotificationState(saved) { saved = it }
    assertEquals(3, center.summary(events).badge)
    center.viewed(events, NoticeTab.FRIENDS)
    assertEquals(2, center.summary(events).badge)
    center.viewed(events, NoticeTab.ALL)
    assertEquals(-1, center.summary(events).badge)
    val restored = NotificationState(saved) {}
    assertEquals(-1, restored.summary(events).badge)
    assertEquals(0, restored.summary(listOf(outgoing)).badge)
    assertEquals(0, restored.summary(emptyList()).badge)
    assertEquals(3, NotificationState(emptySet()) {}.summary(events).badge)
  }

  @Test
  fun aDecisionHasTheSameItemIdentityButANewState() {
    val center = NotificationState(emptySet()) {}
    center.viewed(listOf(friend), NoticeTab.FRIENDS)
    val accepted = friend.copy(status = NoticeStatus.ACCEPTED)
    assertEquals(friend.key, accepted.key)
    assertEquals(0, center.summary(listOf(accepted)).badge)
    assertEquals(1, center.summary(listOf(outgoing.copy(status = NoticeStatus.CONNECTED))).badge)
  }

  @Test
  fun onlyNewIncomingApprovalsTriggerTheBanner() {
    val center = NotificationState(emptySet()) {}
    assertNull(center.incomingRequest(listOf(ticket.copy(action = false))))
    assertEquals(ticket.id, center.incomingRequest(listOf(ticket)))
    assertNull(center.incomingRequest(listOf(ticket)))
    center.viewed(listOf(Notice.security(ticket)), NoticeTab.SECURITY)
    assertNull(center.incomingRequest(emptyList()))
    assertNull(center.incomingRequest(listOf(ticket)))
    assertEquals("8", center.incomingRequest(listOf(ticket.copy(id = "8"))))
  }

  @Test
  fun replacingOneRequestWithAnotherWhileKeepingTheCountNotifiesOnce() {
    val events = InboxEvents()
    var notifications = 0
    fun snapshot(key: String) = mapOf(0 to InboxTip(0, 0, false, false, 1, setOf(key)))
    events.update(snapshot(friend.key), false, {}) { _, _ -> ++notifications }
    events.update(snapshot(group.key), false, {}) { _, _ -> ++notifications }
    events.update(snapshot(group.key), false, {}) { _, _ -> ++notifications }
    assertEquals(1, notifications)
  }
}
