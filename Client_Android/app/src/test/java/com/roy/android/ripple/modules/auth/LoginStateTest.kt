package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.HostedServer
import com.roy.android.ripple.modules.connection.newOperationId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginStateTest {
  @Test
  fun challengesAreBoundToTheirPurposeEvenForTheSameAddressAndServer() {
    for (purpose in PasswordPurpose.entries) {
      val active = LoginState(
        email = "reader@example.test",
        server = HostedServer.EMAIL_ADDRESS,
        purpose = purpose,
        pending = LoginChallenge(newOperationId()),
        resendAtMs = 60_000,
        status = R.string.login_invalid_code
      )
      assertSame(active, active.forScreen(purpose))
      val other = PasswordPurpose.entries.first { it != purpose }
      assertEquals(LoginState(active.email, active.server, other), active.forScreen(other))
      assertEquals(LoginState(active.email, active.server), active.forScreen(null))
    }
  }

  @Test
  fun resetSuccessCarriesOnlyTheAddressAndNoticeBackToSignIn() {
    val done = LoginState(
      email = "reader@example.test",
      server = HostedServer.EMAIL_ADDRESS,
      purpose = PasswordPurpose.RESET,
      status = R.string.password_reset_done,
      pending = LoginChallenge(newOperationId()),
      resendAtMs = 50_000L
    )
    val login = done.forScreen(null)
    assertEquals(LoginState(done.email, done.server, status = R.string.password_reset_done), login)
    assertTrue(login.completed)
    assertFalse(login.forScreen(PasswordPurpose.RESET).completed)
    assertFalse(login.forScreen(PasswordPurpose.REGISTER).completed)
    assertFalse(login.edit("b@example.test").completed)
  }

  @Test
  fun switchingServersDropsThePreviousChallengeAndCooldown() {
    val active = LoginState().bindServer(HostedServer.EMAIL_ADDRESS).copy(pending = LoginChallenge(newOperationId()), resendAtMs = 75_000)
    assertEquals(LoginState(server = "192.0.2.1:7443"), active.bindServer("192.0.2.1:7443"))
  }

  @Test
  fun emailIsDefaultAndNormalizationPreservesAliases() {
    val state = LoginState().edit("  First.Last+Tags@Example.Test  ")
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
  fun inFlightRequestsCannotSwitchAccounts() {
    val busy = LoginState(email = "user@example.test", busy = true)
    assertSame(busy, busy.edit("another@example.test"))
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
  fun reconnectReusesOperationAndStopsAfterOneRetry() {
    val sent = mutableListOf<ByteArray>()
    val result = EmailOperation().run({ RippleClient.OK }) {
      sent.add(it)
      RippleClient.TIMEOUT
    }
    assertEquals(RippleClient.TIMEOUT, result)
    assertEquals(2, sent.size)
    assertSame(sent.first(), sent.last())
  }

  @Test
  fun explicitErrorsAreNotRetriedAndReconnectFailureStopsTheRequest() {
    val operation = EmailOperation()
    for (result in listOf(RippleClient.INVALID_CODE, RippleClient.RATE_LIMITED, RippleClient.PROTOCOL_ERROR)) {
      assertEquals(result, operation.run({ error("Unexpected reconnect") }) { result })
    }
    var sent = 0
    val result = operation.run({ RippleClient.TLS_ERROR }) {
      ++sent
      RippleClient.IO_ERROR
    }
    assertEquals(RippleClient.TLS_ERROR, result)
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
  }
}
