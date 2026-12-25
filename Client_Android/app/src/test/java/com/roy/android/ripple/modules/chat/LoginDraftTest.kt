package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.R
import com.roy.android.ripple.modules.connection.HostedServer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginDraftTest {
  private val state = LoginState(
    server = HostedServer.EMAIL_ADDRESS,
    email = "sample@example.test",
    pending = LoginChallenge(newOperationId()),
    resendAtMs = 90_000L
  )

  private fun draft(source: LoginState = state) = LoginDraft(source, "first", "second", "042", 3, 3, 3)

  @Test
  fun rotationRestoresIndependentFieldsOnceAndErasesTheTemporaryCopies() {
    val saved = draft()
    var buffers = emptyList<CharArray>()
    saved.consume(state.copy(busy = false), true) { password, confirmation, code ->
      assertArrayEquals("first".toCharArray(), password)
      assertArrayEquals("second".toCharArray(), confirmation)
      assertArrayEquals("042".toCharArray(), code)
      buffers = listOfNotNull(password, confirmation, code)
    }
    assertEquals(3, buffers.size)
    assertTrue(buffers.all { field -> field.all { '\u0000' == it } })
    saved.consume(state, true) { _, _, _ -> error("Draft reused") }
  }

  @Test
  fun aReplacedOrExpiredChallengeCannotReuseEnteredDigits() {
    for (next in listOf(null, LoginChallenge(state.pending!!.id), LoginChallenge(newOperationId()))) {
      var restored = false
      draft().consume(state.copy(pending = next), true) { password, _, code ->
        assertArrayEquals("first".toCharArray(), password)
        assertNull(code)
        restored = true
      }
      assertTrue(restored)
    }
  }

  @Test
  fun draftsNeverCrossAccountServerOrScreenBoundaries() {
    val targets = listOf(
      state.edit("second@example.test"),
      state.copy(server = "local"),
      state.copy(status = R.string.registration_done),
      state.select(DemoAccount.BOB)
    )
    for (target in targets) {
      val saved = draft()
      saved.consume(target, true) { _, _, _ -> error("Wrong target") }
      saved.consume(state, true) { _, _, _ -> error("Unconsumed draft") }
    }
    draft().consume(state, false) { _, _, _ -> error("Registration leaked to sign-in") }
    draft().also { it.clear() }.consume(state, true) { _, _, _ -> error("Cleared draft") }
  }

  @Test
  fun demoAndPasswordLoginCanRotateWithoutAnyRegistrationFields() {
    val demo = LoginState(selected = DemoAccount.ALICE, pending = LoginChallenge(newOperationId()))
    var count = 0
    LoginDraft(demo, "", null, "12", 2, 2, 2).consume(demo, false) { _, repeated, code ->
      assertNull(repeated)
      assertArrayEquals("12".toCharArray(), code)
      ++count
    }
    val login = state.cancelEntry()
    LoginDraft(login, "first", null, "", 1, 1, 3).consume(login, false) { password, repeated, code ->
      assertFalse(password.isEmpty())
      assertNull(repeated)
      assertNull(code)
      ++count
    }
    assertEquals(2, count)
  }
}
