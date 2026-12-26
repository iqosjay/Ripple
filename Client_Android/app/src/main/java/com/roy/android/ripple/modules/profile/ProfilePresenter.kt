package com.roy.android.ripple.modules.profile

import android.content.Context
import com.roy.android.ripple.R

internal class ProfilePresenter(val userId: Int) {
  init {
    require(0 < userId)
  }

  // The server assigns this initial name to new accounts. Never expose a sign-in email as a public nickname.
  fun nickname(context: Context, self: Boolean): String? {
    return when {
      self         -> context.getString(R.string.profile_default_name, userId.toString())
      else         -> null
    }
  }
}
