package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.group.GroupRepository

internal fun ChatPresenter.friendChat(id: Int): ChatTarget.Private? {
  val contact = contacts.friend(id) ?: return null
  return if (signedIn) { ChatTarget.Private(id, contact.nickname) } else { null }
}

internal sealed interface ChatTarget {
  val id: Int
  val name: String
  val route: String
  val groupId get() = (this as? Group)?.id
  val friendId get() = (this as? Private)?.id
  val key get() = if (this is Group) { -id } else { id }

  data class Private(override val id: Int, override val name: String) : ChatTarget {
    override val route = RippleRoutes.direct(id)
  }

  data class Group(override val id: Int, override val name: String, val repository: GroupRepository) : ChatTarget {
    init {
      require(name.isNotBlank())
    }

    override val route = RippleRoutes.groupChat(id)
  }
}
