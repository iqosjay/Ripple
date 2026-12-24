package com.roy.android.ripple.modules.profile

import androidx.annotation.StringRes
import com.roy.android.ripple.modules.chat.demoName

internal class ProfilePresenter(val userId: Int) {
  init {
    require(0 < userId)
  }

  // Only the two demo identities have known names until FindUser is available.
  @get:StringRes
  val nickname: Int? = when (userId) {
    1001, 1002 -> demoName(userId)
    else       -> null
  }
}
