package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class ResetPasswordActivity(presenter: LoginPresenter) : PasswordSetupActivity(presenter, PasswordPurpose.RESET) {
  override val route = RippleRoutes.RESET
  override val titleRes = R.string.password_reset_title
}
