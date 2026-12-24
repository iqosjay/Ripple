package com.roy.android.ripple.modules.chat

import android.content.Context
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.group.GroupRepository

internal fun ChatPresenter.privateChat(context: Context): ChatTarget.Private? {
  if (!signedIn) {
    return null
  }
  val peer = demoPeer(userId) ?: return null
  return ChatTarget.Private(peer, profile(peer)?.name ?: context.getString(demoName(peer)))
}

internal sealed interface ChatTarget {
  val id: Int
  val name: String
  val route: String

  data class Private(override val id: Int, override val name: String) : ChatTarget {
    override val route = RippleRoutes.CHAT
  }

  data class Group(override val id: Int, override val name: String, val repository: GroupRepository) : ChatTarget {
    init {
      require(name.isNotBlank())
    }

    override val route = RippleRoutes.groupChat(id)
  }
}
