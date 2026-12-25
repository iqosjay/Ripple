package com.roy.android.ripple

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class RippleRoutesTest {
  @Test
  fun groupCreationNeverResolvesToAnExistingRoom() {
    assertEquals("group/create", RippleRoutes.GROUP_CREATE)
    assertNull(RippleRoutes.groupChatId(RippleRoutes.GROUP_CREATE))
    assertNull(RippleRoutes.groupDetailsId(RippleRoutes.GROUP_CREATE))
  }

  @Test
  fun preservesExistingSavedState() {
    assertEquals("routes", RippleRoutes.STATE_KEY)
    val routes = listOf(
      RippleRoutes.LOGIN, RippleRoutes.DIALOGS, RippleRoutes.CHAT, RippleRoutes.DEBUG, RippleRoutes.SETTINGS,
      RippleRoutes.LANGUAGE, RippleRoutes.HELP, RippleRoutes.ABOUT, RippleRoutes.LICENSES, RippleRoutes.THEME, RippleRoutes.THEME_EDITOR
    )
    assertEquals(listOf("login", "dialogs", "chat", "debug", "settings", "language", "help", "about", "licenses", "theme", "theme_editor"), routes)
    assertEquals("profile/1002", RippleRoutes.profile(1002))
    assertEquals("chat/group/23", RippleRoutes.groupChat(23))
    assertEquals("group/23", RippleRoutes.groupDetails(23))
  }

  @Test
  fun destinationsAcceptOnlyTheirOwnIds() {
    for (id in listOf(1, 1002, Int.MAX_VALUE)) {
      assertEquals(id, RippleRoutes.profileId(RippleRoutes.profile(id)))
      assertEquals(id, RippleRoutes.groupChatId(RippleRoutes.groupChat(id)))
      assertEquals(id, RippleRoutes.groupDetailsId(RippleRoutes.groupDetails(id)))
      assertNull(RippleRoutes.groupDetailsId(RippleRoutes.groupChat(id)))
      assertNull(RippleRoutes.profileId(RippleRoutes.groupDetails(id)))
      assertNull(RippleRoutes.groupChatId(RippleRoutes.profile(id)))
    }
  }

  @Test
  fun rejectsMalformedOrOutOfRangeIds() {
    for (id in listOf("", "0", "-1", "+1", "01", "1/2", " 2", "2147483648")) {
      assertNull(RippleRoutes.profileId("profile/$id"))
      assertNull(RippleRoutes.groupDetailsId("group/$id"))
      assertNull(RippleRoutes.groupChatId("chat/group/$id"))
    }
    assertThrows(IllegalArgumentException::class.java) { RippleRoutes.profile(0) }
    assertThrows(IllegalArgumentException::class.java) { RippleRoutes.groupChat(-1) }
    assertThrows(IllegalArgumentException::class.java) { RippleRoutes.groupDetails(0) }
  }
}
