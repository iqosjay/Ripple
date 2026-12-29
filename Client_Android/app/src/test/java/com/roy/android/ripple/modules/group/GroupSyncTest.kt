package com.roy.android.ripple.modules.group

import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.group.validGroupName
import com.roy.android.ripple.modules.main.DialogSummary
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupSyncTest {
  private fun message(id: Long) = ChatMessage(id, 10 + id, 2, "text".toByteArray(), null, 0, 0, 0, 0, null, null, false)
  private fun result() = GroupReply().apply { this.status = RippleClient.OK }

  @Test
  fun groupNamesCountUnicodeScalarsAndRejectMalformedInput() {
    assertTrue(validGroupName("🌊".repeat(32)))
    assertFalse(validGroupName("🌊".repeat(33)))
    assertFalse(validGroupName("  "))
    assertFalse(validGroupName("a\nb"))
    assertFalse(validGroupName("a\u202eb"))
    assertFalse(validGroupName("a\ud800"))
  }

  @Test
  fun dialogIdentitiesAndDraftsDoNotCollide() {
    val direct = DialogSummary(1, 2, null, "", 0, null)
    val group = direct.copy(groupName = "Test")
    assertEquals(2, direct.key)
    assertEquals(-2, group.key)
    val sync = GroupSync({}, { 100L }) {}
    sync.edit(2, "first")
    sync.edit(3, "second")
    assertEquals("first", sync.draft(2))
    sync.close()
    assertEquals("", sync.draft(2))
    assertEquals("", sync.draft(3))
  }

  @Test
  fun scrollingBackAndReceivingMessagesDoesNotDuplicateOrHideGaps() {
    val latest = GroupThread(12, 1, "Example").latest(listOf(message(7), message(8)), byteArrayOf(7), 1)
    val earlier = latest.prepend(listOf(message(3), message(7)), byteArrayOf(3))
    val overlap = earlier.latest(listOf(message(8), message(9)), byteArrayOf(8), 2)
    assertEquals(listOf(3L, 7L, 8L, 9L), overlap.messages.map { it.id })
    assertArrayEquals(byteArrayOf(3), overlap.earlier)
    val gap = overlap.latest(listOf(message(53), message(54)), byteArrayOf(53), 3)
    assertEquals(listOf(53L, 54L), gap.messages.map { it.id })
    assertArrayEquals(byteArrayOf(53), gap.earlier)
  }

  @Test
  fun receiptOnlyRevisionsReplaceOverlappingMessagesAndPreserveHistory() {
    val room = GroupThread(7, 1, "Room").latest(listOf(message(1), message(3)), byteArrayOf(1), 1)
    val updated = room.latest(listOf(message(3).asRead()), byteArrayOf(3), 2)
    assertEquals(listOf(1L, 3L), updated.messages.map { it.id })
    assertFalse(updated.messages.first().isRead)
    assertTrue(updated.messages.last().isRead)
    assertArrayEquals(byteArrayOf(1), updated.earlier)
  }

  @Test
  fun accessChangeDuringMemberReadRejectsEvenAnUnchangedRoster() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    sync.select(7)
    var revoked = false
    suspend fun refresh(interrupt: Boolean) {
      sync.synchronize(1, true, {
        if (revoked) {
          sync.invalidateProfiles(null)
        }
        revoked
      }) { call ->
        when (call.method) {
          GroupReply.LIST    -> result().apply { this.groups.add(GroupReply.Group(7, 1, "Room", 1)) }
          GroupReply.MEMBERS -> result().apply {
            this.members[1] = "One"
            revoked = interrupt
          }
          else               -> result()
        }
      }
    }
    refresh(false)
    assertEquals("One", sync.threads.getValue(7).members[1])
    refresh(true)
    assertTrue(sync.threads.getValue(7).members.isEmpty())
    assertFalse(sync.observe(7).first().hasAccess())
    revoked = false
    refresh(false)
    assertTrue(sync.observe(7).first().hasAccess())
  }

  @Test
  fun onlyVisibleUnreadMessagesOfOtherMembersInTheActiveRoomAreReportedOnce() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    val sent = mutableListOf<GroupCall>()
    suspend fun refresh() {
      sync.synchronize(1, true) { call ->
        when (call.method) {
          GroupReply.LIST    -> result().apply { this.groups.add(GroupReply.Group(7, 1, "Room", 1)) }
          GroupReply.HISTORY -> result().apply {
            this.messages.add(ChatMessage(1, 11, 1, "own".toByteArray(), null, 0, 0, 0, 0, null, null, false))
            this.messages.add(message(2).asRead())
            this.messages.add(message(3))
            this.messages.add(message(5))
          }
          GroupReply.READ    -> result().also { sent.add(call) }
          else               -> result()
        }
      }
    }
    refresh()
    sync.visible(7, listOf(5L))
    sync.select(7)
    repeat(2) { sync.visible(7, listOf(-1L, 1L, 2L, 3L, 3L, 4L)) }
    refresh()
    assertArrayEquals(longArrayOf(3L), sent.single().readIds)
    assertFalse(sync.hasWork)
    val rows = sync.threads.getValue(7).messages
    assertTrue(rows[2].isRead)
    assertFalse(rows[3].isRead)
  }

  @Test
  fun reopeningAGroupAtLatestSupersedesAnOlderWindowAndInFlightPagination() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    val rooms = result().apply { this.groups.add(GroupReply.Group(7, 1, "Room", 1)) }
    val requests = mutableListOf<GroupCall>()
    suspend fun refresh() {
      sync.synchronize(1, true) { call ->
        when (call.method) {
          GroupReply.LIST    -> rooms
          GroupReply.MEMBERS -> result().apply { this.members[1] = "One" }
          GroupReply.HISTORY -> result().apply {
            requests.add(call)
            this.hasNewer = 0L < call.around || 0L < call.after
            this.messages.add(message(if (this.hasNewer) { 15L } else { 82L }))
          }
          else               -> error("Unexpected method")
        }
      }
    }
    refresh()
    sync.select(7, 15L)
    refresh()
    assertTrue(sync.threads.getValue(7).newer)
    sync.moreRecent(7, false)
    sync.moreRecent(7, true)
    sync.select(0)
    sync.select(7)
    refresh()
    refresh()
    assertEquals(1, requests.count { it.latest })
    assertFalse(sync.loading(7))
    assertFalse(sync.threads.getValue(7).newer)
    assertEquals(82L, sync.threads.getValue(7).messages.last().id)
    sync.select(7, 15L)
    refresh()
    sync.select(0)
    sync.select(7)
    refresh()
    assertEquals(2, requests.count { it.latest })
    assertFalse(sync.threads.getValue(7).newer)
  }

  @Test
  fun unchangedAvatarIsNotFetchedAgainWhenMessagesArrive() = runBlocking {
    val sync = GroupSync({}, { 1L }) {}
    var downloads = 0
    suspend fun refresh(revision: Long, image: Int) {
      val key = ByteArray(16) { image.toByte() }
      sync.synchronize(1, true) { call ->
        val response = result()
        when (call.method) {
          GroupReply.LIST    -> response.groups.add(GroupReply.Group(7, 1, "Room", revision, "Intro", key, byteArrayOf()))
          GroupReply.GET     -> {
            ++downloads
            assertEquals(7, call.id)
            // A corrupt image must fall back to initials without a download on every notification.
            response.groups.add(GroupReply.Group(7, 1, "Room", revision, "Intro", key.copyOf(), byteArrayOf(1)))
          }
          GroupReply.HISTORY -> response.messages.add(message(revision))
          else               -> error("Unexpected method")
        }
        response
      }
      assertArrayEquals(key, sync.threads.getValue(7).avatarId)
    }
    refresh(1, 1)
    refresh(2, 1)
    assertEquals(1, downloads)
    refresh(2, 2)
    assertEquals(2, downloads)
    assertEquals(2L, sync.threads.getValue(7).messages.last().id)
  }

  @Test
  fun accessLostBetweenGroupListingAndAvatarReadClearsDetails() = runBlocking {
    val sync = GroupSync({}, { 1L }) {}
    sync.select(7)
    fun listing(key: ByteArray) = result().apply {
      this.groups.add(GroupReply.Group(7, 1, "Room", 1, "Intro", key, byteArrayOf()))
    }
    sync.synchronize(1, true) { call ->
      when (call.method) {
        GroupReply.LIST    -> listing(byteArrayOf())
        GroupReply.HISTORY -> result()
        GroupReply.MEMBERS -> result().apply { this.members[1] = "Owner" }
        else               -> error("Unexpected method")
      }
    }
    assertEquals("Intro", sync.observe(7).first().description)
    sync.synchronize(1, true) { call ->
      when (call.method) {
        GroupReply.LIST -> listing(ByteArray(16) { 1 })
        GroupReply.GET  -> result().apply { this.status = RippleClient.PERMISSION_DENIED }
        else            -> error("Access lost during refresh")
      }
    }
    assertTrue(sync.threads.isEmpty())
    val details = sync.observe(7).first()
    assertFalse(details.hasAccess())
    assertTrue(details.description.isEmpty() && null == details.photo)
  }

  @Test
  fun changingRoomsDuringAnRpcSchedulesTheNewRosterImmediately() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    sync.select(7)
    val rooms = result().apply {
      this.groups.add(GroupReply.Group(7, 1, "First", 1))
      this.groups.add(GroupReply.Group(8, 1, "Second", 1))
      this.watching = true
    }
    sync.synchronize(1, true) { call ->
      when (call.method) {
        GroupReply.LIST    -> rooms
        GroupReply.MEMBERS -> result().apply { this.members[1] = "One" }
        else               -> result()
      }
    }
    sync.select(8)
    sync.synchronize(1, false) { call ->
      if (GroupReply.MEMBERS == call.method) {
        sync.select(7)
        result().apply { this.members[1] = "One" }
      } else {
        rooms
      }
    }
    assertTrue(sync.hasWork)
    sync.synchronize(1, false) { call ->
      if (GroupReply.MEMBERS == call.method) {
        assertEquals(7, call.id)
        result().apply { this.members[1] = "One" }
      } else {
        rooms
      }
    }
    assertFalse(sync.hasWork)
  }

  @Test
  fun watchesRefreshChangedGroupsAndRetainTheSendKeyAfterTimeout() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    sync.select(7)
    val listing = result().apply {
      this.groups.add(GroupReply.Group(7, 1, "Room", 1))
      this.watching = true
    }
    sync.synchronize(1, true) { call ->
      when (call.method) {
        GroupReply.LIST    -> listing
        GroupReply.HISTORY -> result().apply { this.messages.add(message(1)) }
        GroupReply.MEMBERS -> result().apply {
          this.members[1] = "One"
          this.members[2] = "Two"
        }
        else               -> error("Unexpected method")
      }
    }
    assertTrue(sync.observe(7).first().hasAccess())
    assertEquals(20_000, sync.timeoutMs)
    sync.synchronize(1, false) { error("No busy polling between events") }
    sync.edit(7, "pending")
    sync.send(7)
    var operation = byteArrayOf()
    val failure = sync.synchronize(1, false) {
      operation = it.operation
      result().apply { this.status = RippleClient.TIMEOUT }
    }
    assertEquals(RippleClient.TIMEOUT, failure)
    assertTrue(sync.sending(7))
    assertEquals(16, operation.size)
    sync.edit(7, "newer draft")
    sync.synchronize(1, true) {
      if (GroupReply.SEND == it.method) {
        assertArrayEquals(operation, it.operation)
        result()
      } else {
        listing
      }
    }
    assertFalse(sync.sending(7))
    assertEquals("newer draft", sync.draft(7))
    sync.synchronize(1, true) { result() }
    assertTrue(sync.threads.isEmpty())
    assertTrue(sync.draft(7).isEmpty())
    assertFalse(sync.observe(7).first().hasAccess())
  }
}
