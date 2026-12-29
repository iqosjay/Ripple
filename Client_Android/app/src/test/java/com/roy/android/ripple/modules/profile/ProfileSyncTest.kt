package com.roy.android.ripple.modules.profile

import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.Endpoint
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class ProfileSyncTest {
  private fun endpoint(ip: String = "127.0.0.1", ca: Byte = 1) = Endpoint(ip, 7444, byteArrayOf(ca), ByteArray(16))

  private fun signedIn() = ProfileSync().also { it.bind(10001, endpoint()) }

  @Test
  fun bioIsOptionalAndCountsUnicodeScalars() {
    assertTrue(signedIn().save(null, null, ""))
    assertTrue(signedIn().save(null, null, "🌊".repeat(140)))
    assertFalse(signedIn().save(null, null, "🌊".repeat(141)))
    for (bad in listOf("a\nb", "a\u202Eb", "\uD800")) {
      assertFalse(validBio(bad))
    }
  }

  @Test
  fun genderIsAnIndependentRawSingleLinePatch() {
    for (text in listOf("", "   ", "  我  🌊  ", "e\u0301", "🌊".repeat(32))) {
      val sync = signedIn()
      assertTrue(sync.save(null, null, gender = text))
      val edit = checkNotNull(sync.edit)
      assertEquals(text, edit.gender)
      assertNull(edit.nickname)
      assertNull(edit.avatar)
      assertNull(edit.bio)
    }
    for (text in listOf("🌊".repeat(33), " ".repeat(33), "\uD800", "\uDC00", "a\nb", "\t", "\u0085", "\u061c", "\u200e", "\u2028", "\u202e", "\u2066", "\u206f")) {
      val sync = signedIn()
      assertFalse(sync.save("Other name", null, gender = text))
      assertNull(sync.edit)
    }
    val sync = signedIn()
    assertTrue(sync.save("Name", null))
    assertNull(checkNotNull(sync.edit).gender)
  }

  @Test
  fun onlyTheOriginalServiceAndAccountCanReplayAnEdit() {
    val sync = ProfileSync()
    val avatar = byteArrayOf(1, 2)
    assertFalse(sync.save(null, avatar))
    sync.bind(10001, endpoint())
    assertTrue(sync.save(null, avatar, gender = "  Test  "))
    val original = checkNotNull(sync.edit)
    val operation = original.id
    avatar.fill(0)
    original.avatar?.fill(0)
    original.id.fill(0)
    sync.bind(10001, endpoint())
    val retry = checkNotNull(sync.edit)
    assertSame(original, retry)
    assertArrayEquals(operation, retry.id)
    assertArrayEquals(byteArrayOf(1, 2), retry.avatar)
    assertEquals("  Test  ", retry.gender)
    sync.bind(10002, endpoint())
    assertNull(sync.edit)
    assertFalse(sync.state.saving)
    assertTrue(sync.save(null, null, gender = ""))
    sync.bind(10002, endpoint("127.0.0.2"))
    assertNull(sync.edit)
    assertTrue(sync.save(null, null, gender = "A"))
    sync.bind(10002, endpoint("127.0.0.2", 2))
    assertNull(sync.edit)
    assertTrue(sync.save(null, null, gender = "B"))
    sync.close()
    sync.bind(10002, endpoint("127.0.0.2", 2))
    assertNull(sync.edit)
  }

  @Test
  fun retryRequiresTheAuthenticatedOwnerAndRetainsTheExactOperationAfterALostResponse() = runBlocking {
    val sync = signedIn()
    assertTrue(sync.save(null, null, gender = "  A 🌈 "))
    val edit = checkNotNull(sync.edit)
    val id = edit.id
    val mismatch = sync.submit(10002, { error("Wrong account sent the patch") }) { error("Unexpected reply") }
    assertEquals(RippleClient.PROTOCOL_ERROR, mismatch)
    val timeout = sync.submit(10001, { RippleClient.TIMEOUT }) { error("A timeout cannot commit the patch") }
    assertEquals(RippleClient.TIMEOUT, timeout)
    assertTrue(sync.state.saving)
    sync.bind(10001, endpoint())
    var applied = false
    val retry = sync.submit(10001, {
      assertArrayEquals(id, it.id)
      assertEquals("  A 🌈 ", it.gender)
      RippleClient.OK
    }) {
      applied = true
      RippleClient.OK
    }
    assertEquals(RippleClient.OK, retry)
    assertTrue(applied)
    assertNull(sync.edit)
    assertFalse(sync.state.saving)
  }

  @Test
  fun lateSuccessCannotEnterAnotherSessionOrConsumeItsEdit() = runBlocking {
    suspend fun switch(account: Int, service: Endpoint, logout: Boolean) {
      val sync = signedIn()
      assertTrue(sync.save(null, null, gender = "A"))
      val reply = CompletableDeferred<Int>()
      val first = async(start = CoroutineStart.UNDISPATCHED) {
        sync.submit(10001, { reply.await() }) { error("Stale profile reached the cache") }
      }
      if (logout) {
        sync.close()
      }
      sync.bind(account, service)
      assertTrue(sync.save(null, null, gender = "B"))
      val replacement = sync.edit
      reply.complete(RippleClient.OK)
      assertEquals(RippleClient.PROTOCOL_ERROR, first.await())
      assertSame(replacement, sync.edit)
      assertTrue(sync.state.saving)
    }
    switch(10002, endpoint(), false)
    switch(10001, endpoint("127.0.0.2"), false)
    switch(10001, endpoint(), true)
  }

  @Test
  fun aLateReplyFromThePreviousConnectionCannotFinishAnEditAfterReauthentication() = runBlocking {
    val sync = signedIn()
    assertTrue(sync.save(null, null, gender = ""))
    val edit = sync.edit
    val reply = CompletableDeferred<Int>()
    val first = async(start = CoroutineStart.UNDISPATCHED) {
      sync.submit(10001, { reply.await() }) { error("Previous connection modified the cache") }
    }
    sync.bind(10001, endpoint())
    reply.complete(RippleClient.OK)
    assertEquals(RippleClient.PROTOCOL_ERROR, first.await())
    assertSame(edit, sync.edit)
    assertEquals("", sync.edit?.gender)
  }

  @Test
  fun profileEventsRejectOldRepliesAndAccessChangesDropPeersRegardlessOfRevision() {
    fun card(id: Int, revision: Long) = RippleClient.Profile(id, "Test".toByteArray(), revision, byteArrayOf(), byteArrayOf(), 0, byteArrayOf(), "X".toByteArray())
    val sync = signedIn()
    val old = card(10002, 4)
    sync.visible = 10002
    sync.restore(mapOf(10001 to UserProfile(card(10001, 7), null), 10002 to UserProfile(old, null)))
    sync.changes(false, mapOf(10002 to 4L))
    assertFalse(sync.hasWork)
    sync.changes(false, mapOf(10002 to 6L))
    sync.changes(false, mapOf(10002 to 5L))
    assertTrue(sync.hasWork)
    assertFalse(sync.current(old))
    assertFalse(sync.current(card(10002, 5)))
    assertTrue(sync.current(card(10002, 6)))
    sync.changes(true, emptyMap())
    assertEquals(setOf(10001), sync.state.entries.keys)
    sync.close()
    assertTrue(sync.state.entries.isEmpty())
    assertFalse(sync.hasWork)
  }

  @Test
  fun nicknameLimitCountsUnicodeScalars() {
    assertTrue(validNickname("名字 🐾"))
    assertTrue(validNickname("🐾".repeat(32)))
    assertFalse(validNickname("🐾".repeat(33)))
    assertFalse(validNickname("  "))
    assertFalse(validNickname("name "))
    assertFalse(validNickname("a\nb"))
    assertFalse(validNickname("\u202Ename"))
    assertFalse(validNickname("n\u206Fame"))
    assertFalse(validNickname("\uD800"))
  }

  @Test
  fun onlyOnePendingEditAndExplicitEmptyAvatarForRemoval() {
    val sync = signedIn()
    assertFalse(sync.save(null, null))
    assertFalse(sync.save(" ", null))
    assertFalse(sync.save(null, ByteArray(RippleClient.MAX_AVATAR_BYTES + 1)))
    assertTrue(sync.save(null, ByteArray(0)))
    assertTrue(sync.state.saving)
    assertFalse(sync.save("New name", null))
  }
}
