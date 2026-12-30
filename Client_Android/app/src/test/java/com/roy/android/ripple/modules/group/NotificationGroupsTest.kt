package com.roy.android.ripple.modules.group

import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import java.util.UUID
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NotificationGroupsTest {
  private fun ok() = GroupReply().apply { this.status = RippleClient.OK }

  // Exercise exactly the same methods that fill a response in the native bridge.
  private fun room(owner: Int, count: Int) = ok().apply {
    val method = GroupReply::class.java.declaredMethods.single { "addGroup" == it.name }
    method.isAccessible = true
    method.invoke(this, 7, owner, "Team".toByteArray(), 1L, byteArrayOf(), byteArrayOf(), byteArrayOf(), GroupReply.APPROVAL, count, 3)
  }

  private fun request(id: Long) = ok().apply {
    val method = GroupReply::class.java.declaredMethods.single { "application" == it.name }
    method.isAccessible = true
    method.invoke(this, id, 13, "Guest".toByteArray(), false)
  }

  @Test
  fun ownerCanReviewFromTheCenterWithoutOpeningOrReadingTheRoom() = runBlocking {
    val reviewed = mutableListOf<Long>()
    val sync = GroupSync({}, { 100L }, decision = { _, item, _ -> reviewed.add(item.applicationId) }) {}
    var current = 12L
    suspend fun refresh() {
      sync.synchronize(11, true) { call ->
        when (call.method) {
          GroupReply.LIST         -> room(11, if (0L < current) { 1 } else { 0 })
          GroupReply.HISTORY      -> ok()
          GroupReply.MEMBERS      -> ok().apply { this.members[11] = "Owner" }
          GroupReply.APPLICATIONS -> request(current)
          GroupReply.DECIDE       -> {
            assertTrue(call.accept)
            assertEquals(current, call.application)
            current = 0L
            ok()
          }
          else                    -> error("Unexpected request")
        }
      }
    }
    refresh()
    assertEquals(12L, sync.threads.getValue(7).details(11).reviewable().single().applicationId)
    current = 15L
    refresh()
    assertEquals(15L, sync.threads.getValue(7).details(11).reviewable().single().applicationId)
    val decision = async(start = CoroutineStart.UNDISPATCHED) {
      sync.execute(7, GroupAction.DecideJoin(15L, true), UUID.randomUUID())
    }
    refresh()
    decision.await()
    assertEquals(listOf(15L), reviewed)
    assertTrue(sync.threads.getValue(7).applications.isEmpty())
    assertEquals(3, sync.threads.getValue(7).unread)
  }

  @Test
  fun nonOwnersNeverFetchApplicationsEvenIfTheListingHasPendingRequests() = runBlocking {
    val sync = GroupSync({}, { 100L }) {}
    sync.synchronize(12, true) { call ->
      when (call.method) {
        GroupReply.LIST    -> room(11, 2)
        GroupReply.HISTORY -> ok()
        else               -> error("Unexpected request")
      }
    }
    assertTrue(sync.threads.getValue(7).applications.isEmpty())
  }
}
