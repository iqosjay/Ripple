package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes

internal class RegisterActivity(presenter: LoginPresenter) : PasswordSetupActivity(presenter, PasswordPurpose.REGISTER) {
  override val route = RippleRoutes.REGISTER
  override val titleRes = R.string.register_title
}
