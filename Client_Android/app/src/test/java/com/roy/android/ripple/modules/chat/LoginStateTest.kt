package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.connection.HostedServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginStateTest {
  @Test
  fun returningFromCodeEntryKeepsTheDemoAccountAndCooldown() {
    val state = LoginState(
      selected = DemoAccount.BOB, server = HostedServer.DEMO_ADDRESS,
      pending = LoginChallenge(newOperationId()), resendAtMs = 5_000L, status = 1
    )
    val busy = state.copy(busy = true)
    assertSame(busy, busy.cancelEntry())
    val cancelled = state.cancelEntry()
    assertFalse(cancelled.challenge)
    assertEquals(DemoAccount.BOB, cancelled.selected)
    assertEquals(0, cancelled.status)
    assertEquals(2_000L, cancelled.remainingMs(3_000L))
    assertEquals(0L, cancelled.remainingMs(5_000L))
    assertSame(cancelled, cancelled.cancelEntry())
  }

  @Test
  fun onlyTheDeploymentStartsInDemoModeAndReattachmentPreservesTheChoice() {
    val demo = LoginState().bindServer(HostedServer.DEMO_ADDRESS)
    assertEquals(DemoAccount.ALICE, demo.selected)
    assertTrue(demo.hostedDemo)
    val bob = demo.select(DemoAccount.BOB)
    assertSame(bob, bob.bindServer(HostedServer.DEMO_ADDRESS))
    val email = bob.select(null).edit("user@example.test")
    assertNull(email.selected)
    assertSame(email, email.bindServer(HostedServer.DEMO_ADDRESS))
    assertNull(LoginState().bindServer("192.0.2.1:7443").selected)
    assertNull(LoginState().bindServer("${HostedServer.IP}:8443").selected)
  }

  @Test
  fun switchingBetweenHostedEndpointsDiscardsChallengesAndSelectsTheRightForm() {
    val previous = LoginState(selected = DemoAccount.BOB)
    val email = previous.bindServer(HostedServer.EMAIL_ADDRESS)
    assertNull(email.selected)
    val challenge = email.copy(pending = LoginChallenge(newOperationId()), resendAtMs = 60_000)
    val demo = challenge.select(DemoAccount.ALICE).bindServer(HostedServer.DEMO_ADDRESS)
    assertEquals(LoginState(selected = DemoAccount.ALICE, server = HostedServer.DEMO_ADDRESS), demo)
    assertEquals(email, demo.select(null).bindServer(HostedServer.EMAIL_ADDRESS))
  }

  @Test
  fun switchingServersDropsThePreviousChallengeAndCooldown() {
    val active = LoginState().bindServer(HostedServer.DEMO_ADDRESS).copy(pending = LoginChallenge(newOperationId()), resendAtMs = 75_000)
    assertEquals(LoginState(server = "192.0.2.1:7443"), active.bindServer("192.0.2.1:7443"))
  }

  @Test
  fun emailIsDefaultAndNormalizationPreservesAliases() {
    val state = LoginState().edit("  First.Last+Tags@Example.Test  ")
    assertNull(state.selected)
    assertEquals("first.last+tags@example.test", state.address)
    assertTrue(state.edit("K@example.test").address.isEmpty())
    assertTrue(state.edit("user @example.test").address.isEmpty())
  }

  @Test
  fun challengeBelongsToOneCanonicalAddress() {
    val state = LoginState(email = "user@example.test", pending = LoginChallenge(newOperationId()), resendAtMs = 90_000)
    val same = state.edit("User@Example.Test ")
    assertTrue(same.challenge)
    assertEquals(90_000L, same.resendAtMs)
    val changed = same.edit("someone@example.test")
    assertFalse(changed.challenge)
    assertEquals(0L, changed.resendAtMs)
  }

  @Test
  fun changingModeDiscardsThePreviousChallenge() {
    val state = LoginState(email = "user@example.test", server = "localhost", pending = LoginChallenge(newOperationId()), resendAtMs = 90_000)
    val demo = state.select(DemoAccount.ALICE)
    assertEquals(LoginState(selected = DemoAccount.ALICE, server = "localhost"), demo)
    assertSame(demo, demo.edit("another@example.test"))
    assertEquals(LoginState(server = "localhost"), demo.copy(pending = LoginChallenge(newOperationId())).select(null))
  }

  @Test
  fun inFlightRequestsCannotSwitchAccounts() {
    val busy = LoginState(email = "user@example.test", busy = true)
    assertSame(busy, busy.edit("another@example.test"))
    assertSame(busy, busy.select(DemoAccount.BOB))
  }

  @Test
  fun cooldownUsesTheServerDeadlineAcrossRecreationAndSleep() {
    val state = LoginState(resendAtMs = 65_500L)
    assertEquals(60_000L, state.remainingMs(5_500L))
    assertEquals(1L, state.copy().remainingMs(65_499L))
    assertEquals(0L, state.remainingMs(65_500L))
    assertEquals(0L, state.remainingMs(180_000L))
  }

  @Test
  fun onlyFixturesHaveADemoConversation() {
    assertEquals(1002, demoPeer(1001))
    assertEquals(1001, demoPeer(1002))
    for (id in listOf(0, 1003, 10000, Int.MAX_VALUE)) {
      assertNull(demoPeer(id))
      assertNull(DemoAccount.forId(id))
    }
  }

  @Test
  fun reconnectReusesOperationAndStopsAfterOneRetry() {
    val sent = mutableListOf<ByteArray>()
    val result = EmailOperation().run({ DemoClient.OK }) {
      sent.add(it)
      DemoClient.TIMEOUT
    }
    assertEquals(DemoClient.TIMEOUT, result)
    assertEquals(2, sent.size)
    assertSame(sent.first(), sent.last())
  }

  @Test
  fun explicitErrorsAreNotRetriedAndReconnectFailureStopsTheRequest() {
    val operation = EmailOperation()
    for (result in listOf(DemoClient.INVALID_CODE, DemoClient.RATE_LIMITED, DemoClient.PROTOCOL_ERROR)) {
      assertEquals(result, operation.run({ error("Unexpected reconnect") }) { result })
    }
    var sent = 0
    val result = operation.run({ DemoClient.TLS_ERROR }) {
      ++sent
      DemoClient.IO_ERROR
    }
    assertEquals(DemoClient.TLS_ERROR, result)
    assertEquals(1, sent)
  }
  @Test
  fun passwordRulesCountCodePointsAndKeepSpaces() {
    assertTrue(validPassword("🌊".repeat(15)))
    assertTrue(validPassword("  leading and trailing spaces  "))
    assertFalse(validPassword("a".repeat(14)))
    assertFalse(validPassword("a".repeat(129)))
    assertFalse(validPassword(" ".repeat(20)))
    assertFalse(validPassword("line\nbreaks are forbidden"))
  }

  @Test
  fun registrationHandoffIsOneUseAndNeverCrossesServersOrMailboxes() {
    val state = LoginState(email = "a@example.test", server = HostedServer.EMAIL_ADDRESS)
    val handoff = RegistrationHandoff()
    val password = "a single-use passphrase".toCharArray()
    handoff.set(state, password)
    assertTrue(password.contentEquals(handoff.take(state)))
    assertNull(handoff.take(state))
    handoff.set(state, password)
    assertNull(handoff.take(state.edit("b@example.test")))
    assertNull(handoff.take(state))
    handoff.set(state, password)
    assertNull(handoff.take(state.copy(server = "127.0.0.1:7444")))
    handoff.set(state, password)
    assertNull(handoff.take(state.copy(selected = DemoAccount.ALICE)))
  }
}
