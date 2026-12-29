package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.Endpoint
import com.roy.android.ripple.modules.connection.fixtureEndpoint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginPresenterTest {
  private class Session(override val signedIn: Boolean = false) : LoginPresenter.Session {
    override fun launchLogin(action: suspend (RippleClient) -> Unit) = error("Unexpected login request")
    override suspend fun onSignedIn(link: RippleClient, endpoint: Endpoint) = error("Unexpected session change")
  }

  private class Screen : LoginPresenter.View {
    var state: LoginState? = null

    override fun render(state: LoginState) {
      this.state = state
    }
  }

  @Test
  fun returningToLoginPreservesEmailButDropsStateOnServerSwitch() {
    var endpoint = fixtureEndpoint()
    val presenter = LoginPresenter({ endpoint }, Session())
    val login = Screen()
    val register = Screen()
    presenter.attach(login)
    presenter.editEmail("reader@example.org")
    presenter.attach(register, PasswordPurpose.REGISTER)
    presenter.detach(login)
    assertEquals("reader@example.org", register.state?.email)
    presenter.setPassword("", "", "")
    assertEquals(R.string.login_invalid_code, register.state?.status)
    assertEquals(0, login.state?.status)
    presenter.detach(register)
    presenter.attach(login)
    assertEquals("reader@example.org", login.state?.email)
    endpoint = fixtureEndpoint(port = 7444)
    presenter.attach(login)
    assertEquals("", login.state?.email)
    assertEquals(0, login.state?.status)
    assertNull(presenter.resumeSignIn())
  }

  @Test
  fun resetUsesItsOwnFormAndNeverSubmitsBeforeReceivingAChallenge() {
    val presenter = LoginPresenter({ fixtureEndpoint() }, Session())
    val login = Screen()
    val reset = Screen()
    presenter.attach(login)
    presenter.editEmail("reader@example.org")
    presenter.attach(reset, PasswordPurpose.RESET)
    presenter.detach(login)
    assertEquals(PasswordPurpose.RESET, reset.state?.purpose)
    presenter.setPassword("012345", "a new passphrase", "a new passphrase")
    assertEquals(R.string.login_invalid_code, reset.state?.status)
    presenter.signIn("a new passphrase")
    presenter.detach(reset)
    presenter.attach(login)
    assertEquals("reader@example.org", login.state?.email)
    assertNull(login.state?.purpose)
    assertEquals(0, login.state?.status)
    assertNull(presenter.resumeSignIn())
  }

  @Test
  fun revokedAndExplicitLogoutResetDifferentNotices() {
    val presenter = LoginPresenter({ fixtureEndpoint() }, Session())
    val view = Screen()
    presenter.reset(expired = true)
    presenter.attach(view)
    assertEquals(R.string.login_expired, view.state?.status)
    presenter.editEmail("reader@example.org")
    presenter.reset()
    presenter.attach(view)
    assertTrue(presenter.state.email.isEmpty())
    assertEquals(0, view.state?.status)
  }

  @Test
  fun activeAccountIgnoresDelayedLoginAndRegistrationActions() {
    val presenter = LoginPresenter({ fixtureEndpoint() }, Session(signedIn = true))
    presenter.requestCode()
    presenter.setPassword("", "", "")
    presenter.signIn("")
    assertEquals(LoginState(), presenter.state)
  }
}
