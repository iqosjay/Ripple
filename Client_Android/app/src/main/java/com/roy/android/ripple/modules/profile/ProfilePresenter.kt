package com.roy.android.ripple.modules.profile

import android.content.Context
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.DemoAccount

internal class ProfilePresenter(val userId: Int) {
  init {
    require(0 < userId)
  }

  // The server assigns this initial name to new accounts. Never expose a sign-in email as a public nickname.
  fun nickname(context: Context, self: Boolean): String? {
    val demo = DemoAccount.forId(userId)
    return when {
      null != demo -> context.getString(demo.label)
      self         -> context.getString(R.string.profile_default_name, userId.toString())
      else         -> null
    }
  }
}
