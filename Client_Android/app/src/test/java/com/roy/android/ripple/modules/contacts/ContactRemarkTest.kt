package com.roy.android.ripple.modules.contacts

import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.storage.HomeSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ContactRemarkTest {
  private fun profile(id: Int) = RippleClient.Profile(id, "Dana".toByteArray(), 4L, byteArrayOf(), byteArrayOf(), 0, byteArrayOf(), byteArrayOf())

  @Test
  fun accessChangesRemoveCachedContactsEvenAtTheSameProfileRevision() {
    val sync = ContactSync({}, { emptySet() }, {}) {}
    val contact = ContactReply.Contact(0L, profile(10011), false, false)
    val snapshot = HomeSnapshot(null, listOf(contact), emptyMap(), emptyMap())
    sync.restore(snapshot)
    assertFalse(sync.outdated(mapOf(10011 to 4L)))
    assertTrue(sync.outdated(mapOf(10011 to 5L)))
    sync.invalidateProfiles(10012)
    assertEquals(contact, sync.friend(10011))
    sync.invalidateProfiles(null)
    assertNull(sync.friend(10011))
    assertFalse(sync.loaded)
  }

  @Test
  fun nameAndSearchArePrivateToEachAccount() {
    val source = profile(10012)
    val own = ContactReply.Contact(0L, source, false, false, "Coach")
    val other = ContactReply.Contact(0L, source, false, false)
    assertEquals("Coach", own.nickname)
    assertEquals("Dana", own.profile.nickname)
    assertEquals("Dana", other.nickname)
    assertTrue(own.matchesContact("coa"))
    assertTrue(own.matchesContact("DANA"))
    assertTrue(own.matchesContact("@10012"))
    assertEquals("address@example.test", "address@example.test".idQuery())
    assertTrue(own.matchesContact("10012"))
    assertFalse(other.matchesContact("Coach"))
  }

  @Test
  fun pendingAndBotCannotBeEdited() {
    assertFalse(ContactReply.Contact(0L, profile(1), false, false).canSetRemark())
    assertFalse(ContactReply.Contact(1L, profile(10012), true, true).canSetRemark())
    assertFalse(ContactReply.Contact(1L, profile(10012), false, true).canSetRemark())
    assertTrue(ContactReply.Contact(0L, profile(10012), false, false).canSetRemark())
  }

  @Test
  fun clearingAndUnicodeScalarLimits() {
    val face = "\uD83D\uDE42"
    assertEquals("", normalizeRemark("  "))
    assertEquals("Team", normalizeRemark("  Team "))
    assertEquals(face.repeat(32), normalizeRemark(face.repeat(32)))
    assertNull(normalizeRemark(face.repeat(33)))
    assertNull(normalizeRemark("\uD83D"))
    assertNull(normalizeRemark("A\nB"))
    assertNull(normalizeRemark("A\u202EB"))
  }

  @Test
  fun homeCacheKeepsPrivateAndPublicNamesSeparate() {
    val contact = ContactReply.Contact(0L, profile(10012), false, false, "Coach")
    val snapshot = HomeSnapshot(null, listOf(contact), emptyMap(), emptyMap())
    val restored = HomeSnapshot.decode(snapshot.encode()).contacts.single()
    assertEquals("Coach", restored.remark)
    assertEquals("Coach", restored.nickname)
    assertEquals("Dana", restored.profile.nickname)
  }
}
