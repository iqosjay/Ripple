package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.R
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatNoticeTest {
  @Test
  fun connectingTitleDoesNotMaskErrorsOrOnlineState() {
    val starting = ChatState(1001)
    val failed = starting.copy(status = R.string.account_storage)
    assertTrue(starting.connecting)
    assertFalse(failed.connecting)
    assertTrue(failed.copy(status = 0).connecting)
    assertFalse(starting.copy(online = true).connecting)
    assertFalse(failed.copy(online = true).connecting)
  }
}
