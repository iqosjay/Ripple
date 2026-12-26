package com.roy.android.ripple.modules.profile

import com.roy.android.ripple.core.RippleClient
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ProfileSyncTest {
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
    val sync = ProfileSync()
    assertFalse(sync.save(null, null))
    assertFalse(sync.save(" ", null))
    assertFalse(sync.save(null, ByteArray(RippleClient.MAX_AVATAR_BYTES + 1)))
    assertTrue(sync.save(null, ByteArray(0)))
    assertTrue(sync.state.saving)
    assertFalse(sync.save("New name", null))
  }
}
