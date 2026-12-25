package com.roy.android.ripple.modules.group

import android.graphics.Bitmap
import kotlinx.coroutines.flow.Flow
import java.util.UUID

// Bind the source to one account. Combine GetGroup, the current conversation and all
// member batches before emitting. Only owners should receive pending join applications.
internal interface GroupRepository {
  fun observe(groupId: Int): Flow<GroupDetails>

  // Return only after server acceptance. Publish the new snapshot and reuse operationId
  // for transport retries. The server must check authorization independently of the UI.
  suspend fun execute(groupId: Int, action: GroupAction, operationId: UUID)
}

internal enum class GroupRole {
  UNKNOWN, MEMBER, OWNER
}

internal enum class GroupJoinPolicy {
  UNKNOWN, OPEN, APPROVAL
}

internal data class GroupMember(val userId: Int, val nickname: String, val role: GroupRole)

internal data class GroupJoinRequest(val applicationId: Long, val userId: Int, val nickname: String)

internal sealed interface GroupAction {
  data class Mute(val muted: Boolean) : GroupAction
  data class DecideJoin(val applicationId: Long, val accept: Boolean) : GroupAction
  data object Leave : GroupAction
  data object Dissolve : GroupAction
}

internal data class GroupDetails(
  val groupId: Int,
  val name: String,
  val viewerId: Int,
  val ownerId: Int,
  val myRole: GroupRole,
  val joinPolicy: GroupJoinPolicy,
  val muted: Boolean,
  val members: List<GroupMember>,
  val pending: List<GroupJoinRequest> = emptyList(),
  val dissolved: Boolean = false,
  val description: String = "",
  val photo: Bitmap? = null
) {
  // Never infer ownership from a route, a display name, or the first member in the list.
  fun hasAccess(): Boolean {
    if (dissolved || 0 >= groupId || 0 >= viewerId || 0 >= ownerId || GroupRole.UNKNOWN == myRole) {
      return false
    }
    val ids = HashSet<Int>()
    for (member in members) {
      if (0 >= member.userId || !ids.add(member.userId)) {
        return false
      }
      if ((ownerId == member.userId) != (GroupRole.OWNER == member.role)) {
        return false
      }
      if (viewerId == member.userId && myRole != member.role) {
        return false
      }
    }
    return viewerId in ids && ownerId in ids
  }

  fun canReview() = GroupRole.OWNER == myRole && GroupJoinPolicy.APPROVAL == joinPolicy && hasAccess()

  fun reviewable(): List<GroupJoinRequest> {
    if (!canReview() || pending.isEmpty()) {
      return emptyList()
    }
    val memberIds = members.mapTo(HashSet()) { it.userId }
    val counts = pending.groupingBy { it.applicationId }.eachCount()
    return pending.filter { 0 < it.applicationId && 0 < it.userId && it.userId !in memberIds && 1 == counts[it.applicationId] }
  }

  fun allows(action: GroupAction): Boolean {
    if (!hasAccess()) {
      return false
    }
    return when (action) {
      is GroupAction.Mute       -> action.muted != muted
      is GroupAction.DecideJoin -> canReview() && null != request(action.applicationId)
      GroupAction.Leave         -> GroupRole.MEMBER == myRole
      GroupAction.Dissolve      -> GroupRole.OWNER == myRole
    }
  }

  fun request(applicationId: Long): GroupJoinRequest? {
    return reviewable().firstOrNull { applicationId == it.applicationId }
  }
}
