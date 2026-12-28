package com.roy.android.ripple.modules.group

import com.roy.android.ripple.R
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupCreatePresenterTest {
  @Test
  fun descriptionAllowsLineBreaksAndCountsCodePoints() {
    assertTrue(validGroupDescription(""))
    assertTrue(validGroupDescription("first\nsecond"))
    assertTrue(validGroupDescription("🌊".repeat(256)))
    assertFalse(validGroupDescription("🌊".repeat(257)))
    assertFalse(validGroupDescription("a\u0000b"))
    assertFalse(validGroupDescription("a\u202eb"))
    assertFalse(validGroupDescription("a\ud800"))
  }

  @Test
  fun createValidatesBeforeSendingAndSurvivesRepeatedTaps() {
    val sent = mutableListOf<GroupCall>()
    val form = GroupCreatePresenter { sent.add(it) }
    form.submit(true, emptySet())
    assertEquals(R.string.group_name_hint, form.error)
    form.name = "  Ripple  "
    form.description = "x".repeat(257)
    form.submit(true, emptySet())
    assertEquals(R.string.group_description_error, form.error)
    form.description = "  first\nsecond  "
    form.submit(false, emptySet())
    assertEquals(R.string.server_network_error, form.error)
    assertTrue(sent.isEmpty())
    repeat(3) { form.submit(true, emptySet()) }
    val request = sent.single()
    assertEquals(GroupReply.CREATE, request.method)
    assertEquals(GroupReply.APPROVAL, request.policy)
    assertEquals("Ripple", request.text)
    assertEquals("first\nsecond", request.description)
    assertEquals(16, request.operation.size)
    form.reset()
    assertTrue(form.busy)
    form.complete(request, GroupReply().apply { this.status = RippleClient.UNSUPPORTED })
    assertEquals(R.string.group_profile_unsupported, form.error)
    assertFalse(form.busy)
    assertEquals("  Ripple  ", form.name)
  }

  @Test
  fun joinUsesOnlyTheGroupNumberAndRetainsTheCreateDraft() {
    val sent = mutableListOf<GroupCall>()
    val form = GroupCreatePresenter { sent.add(it) }
    form.name = "Draft"
    form.description = "Keep this text"
    form.joining = true
    form.number = "0"
    form.submit(true, emptySet())
    assertEquals(R.string.group_number_hint, form.error)
    form.number = "123456"
    form.submit(true, emptySet())
    val join = sent.single()
    assertEquals(GroupReply.JOIN, join.method)
    assertEquals(123456, join.id)
    assertTrue(join.text.isEmpty() && join.description.isEmpty() && join.avatar.isEmpty())
    form.complete(join, GroupReply().apply { this.status = RippleClient.NOT_FOUND })
    assertEquals(R.string.group_not_found, form.error)
    assertEquals("Keep this text", form.description)
    form.submit(false, setOf(123456))
    assertEquals(123456, form.destination)
    assertEquals(1, sent.size)
    form.reset()
    assertFalse(form.busy)
    assertTrue(form.description.isEmpty())
  }

  @Test
  fun pendingAdmissionDoesNotOpenAnUnauthorizedChat() {
    val sent = mutableListOf<GroupCall>()
    val form = GroupCreatePresenter { sent.add(it) }
    form.joining = true
    form.number = "7"
    form.submit(true, emptySet())
    form.complete(sent.single(), GroupReply().apply {
      this.status = RippleClient.OK
      this.groupId = 7
      this.pending = true
    })
    assertTrue(form.submitted)
    assertFalse(form.busy)
    assertEquals(0, form.destination)
  }

  @Test
  fun renamePreservesOpenAdmissionAndTheCurrentPhoto() {
    val sent = mutableListOf<GroupCall>()
    val form = GroupCreatePresenter { sent.add(it) }
    form.edit(GroupThread(7, 1, "First", policy = GroupJoinPolicy.OPEN))
    assertFalse(form.approval)
    form.name = "Second"
    form.submit(true, setOf(7))
    val update = sent.single()
    assertEquals(GroupReply.UPDATE, update.method)
    assertEquals("Second", update.text)
    assertEquals(0, update.policy)
    assertFalse(update.changeAvatar)
    form.leave()
    form.complete(update, GroupReply().apply {
      this.status = RippleClient.OK
      this.groupId = 7
    })
    assertEquals(0, form.destination)
    assertFalse(form.busy)
    assertTrue(form.approval)
  }

  @Test
  fun approvalAndPhotoRemovalCanBeSavedWithoutResendingTheName() {
    val sent = mutableListOf<GroupCall>()
    val form = GroupCreatePresenter { sent.add(it) }
    form.edit(GroupThread(7, 1, "Room", policy = GroupJoinPolicy.OPEN))
    form.approval = true
    form.removeAvatar = true
    form.submit(true, setOf(7))
    val update = sent.single()
    assertEquals(GroupReply.APPROVAL, update.policy)
    assertTrue(update.changeAvatar)
    assertTrue(update.avatar.isEmpty())
    assertTrue(update.text.isEmpty())
  }

  @Test
  fun reconnectReusesTheOperationAndPublishesTheCreatedRoom() = runBlocking {
    val sync = GroupSync({}, { 1L }) {}
    val form = sync.creation
    form.name = "Room"
    form.description = "Description"
    form.submit(true, emptySet())
    lateinit var original: ByteArray
    val first = sync.synchronize(11, true) {
      original = it.operation
      GroupReply().apply { this.status = RippleClient.TIMEOUT }
    }
    assertEquals(RippleClient.TIMEOUT, first)
    assertTrue(form.busy)
    form.submit(true, emptySet())
    val room = GroupReply.Group(42, 11, "Room", 1, "Description", byteArrayOf(), byteArrayOf())
    var writes = 0
    sync.synchronize(11, true) { call ->
      val reply = GroupReply().apply { this.status = RippleClient.OK }
      if (GroupReply.CREATE == call.method) {
        ++writes
        assertArrayEquals(original, call.operation)
        reply.groupId = 42
      }
      if (GroupReply.CREATE == call.method || GroupReply.LIST == call.method) {
        reply.groups.add(room)
      }
      reply
    }
    assertEquals(1, writes)
    assertEquals(42, form.destination)
    assertEquals("Description", sync.threads.getValue(42).description)
    assertFalse(sync.hasWork)
  }
}
