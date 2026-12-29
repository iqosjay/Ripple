package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.RippleClient.ChatAction
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatActionsTest {
  private val actions = ChatActions()

  @Test
  fun typingCoalescesAndStopsFourSecondsAfterLastEdit() {
    assertTrue(actions.change(42, ChatAction.TYPING, 0))
    assertEquals(0, actions.timeoutMs(20_000, 0))
    assertEquals(ChatActions.Outgoing(42, ChatAction.TYPING), actions.take(0))
    assertFalse(actions.change(42, ChatAction.TYPING, 1_500))
    assertEquals(1_500, actions.timeoutMs(20_000, 1_500))
    assertNull(actions.take(2_999))
    assertEquals(ChatAction.TYPING, actions.take(3_000)?.kind)
    assertEquals(2_500, actions.timeoutMs(20_000, 3_000))
    assertEquals(ChatActions.Outgoing(42, ChatAction.IDLE), actions.take(5_500))
    assertEquals(20_000, actions.timeoutMs(20_000, 5_500))
    assertNull(actions.take(6_000))
  }

  @Test
  fun noDelayedTypingAfterSendOrSlowTransfer() {
    actions.change(42, ChatAction.TYPING, 0)
    actions.stop(42)
    assertNull(actions.take(500))
    actions.change(42, ChatAction.TYPING, 1_000)
    assertNull(actions.take(5_000))
  }

  @Test
  fun recordingRefreshesUntilCanceledAndDoesNotLeakAcrossRooms() {
    actions.change(42, ChatAction.AUDIO, 0)
    assertEquals(ChatAction.AUDIO, actions.take(0)?.kind)
    assertEquals(ChatAction.AUDIO, actions.take(7_000)?.kind)
    actions.change(43, ChatAction.VIDEO, 7_100)
    assertEquals(ChatActions.Outgoing(42, ChatAction.IDLE), actions.take(7_100))
    assertFalse(actions.stop(42))
    assertEquals(ChatActions.Outgoing(43, ChatAction.VIDEO), actions.take(7_101))
    assertTrue(actions.stop(43))
    assertEquals(ChatActions.Outgoing(43, ChatAction.IDLE), actions.take(7_102))
    assertNull(actions.take(7_103))
  }

  @Test
  fun groupBotAndThinkingAreNeverSent() {
    assertFalse(actions.change(-42, ChatAction.VIDEO, 0))
    assertFalse(actions.change(1, ChatAction.TYPING, 0))
    assertFalse(actions.change(42, ChatAction.THINKING, 0))
    assertNull(actions.take(0))
  }

  @Test
  fun incomingExpiresFromRemainingTimeAndClearsOnIdleOrDisconnect() {
    actions.receive(42, ChatAction.TYPING, 10, 200)
    actions.receive(1, ChatAction.THINKING, 90_000, 200)
    assertEquals(ChatAction.TYPING, actions.current(42, 209)?.kind)
    assertNull(actions.current(42, 210))
    assertEquals(ChatAction.THINKING, actions.current(1, 5_000)?.kind)
    actions.receive(1, ChatAction.IDLE, 0, 5_001)
    assertNull(actions.current(1, 5_001))
    actions.receive(42, ChatAction.AUDIO, 100, 6_000)
    actions.change(42, ChatAction.TYPING, 6_010)
    actions.clear()
    assertNull(actions.current(42, 6_011))
    assertNull(actions.take(6_011))
  }
}
