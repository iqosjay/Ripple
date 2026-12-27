package com.roy.android.ripple.modules.group

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupDetailsTest {
  private val owner = GroupMember(11, "", GroupRole.OWNER)
  private val member = GroupMember(12, "", GroupRole.MEMBER)
  private val request = GroupJoinRequest(37L, 13, "")
  private val group = GroupDetails(
    groupId = 10,
    name = "",
    viewerId = owner.userId,
    ownerId = owner.userId,
    myRole = owner.role,
    joinPolicy = GroupJoinPolicy.APPROVAL,
    muted = false,
    members = listOf(member, owner),
    pending = listOf(request)
  )
  private val accept = GroupAction.DecideJoin(request.applicationId, true)

  @Test
  fun sharedReturnUsesTheCurrentMemberIdentityAndPrefersRemarks() {
    val first = GroupRow.Member(owner.copy(nickname = "Owner"), true)
    val next = GroupRow.Member(member.copy(nickname = "Member"), false, "Friend")
    val rows = listOf(GroupRow.Status(0), first, next)
    assertEquals("Owner", first.displayName)
    assertEquals("Friend", next.displayName)
    assertEquals("Member", next.copy(remark = " ").displayName)
    assertEquals(2, rows.memberIndex(member.userId))
    assertEquals(1, rows.drop(1).memberIndex(member.userId))
    assertEquals(-1, rows.dropLast(1).memberIndex(member.userId))
    assertEquals(1, memberColumns(70, 80))
    assertEquals(4, memberColumns(360, 80))
    assertEquals(8, memberColumns(1440, 80))
  }

  @Test
  fun memberMayLeaveAndMuteButCannotManageGroup() {
    val details = group.copy(viewerId = member.userId, myRole = member.role)
    assertTrue(details.allows(GroupAction.Mute(true)))
    assertFalse(details.allows(GroupAction.Mute(false)))
    assertTrue(details.allows(GroupAction.Leave))
    assertFalse(details.allows(GroupAction.Dissolve))
    assertFalse(details.allows(accept))
  }

  @Test
  fun ownerMayOnlyReviewPendingApplicationsInApprovalGroups() {
    assertTrue(group.allows(GroupAction.Dissolve))
    assertFalse(group.allows(GroupAction.Leave))
    assertTrue(group.allows(GroupAction.Mute(true)))
    assertTrue(group.allows(accept))
    assertTrue(group.allows(accept.copy(accept = false)))
    assertFalse(group.copy(pending = emptyList()).allows(accept))
    assertFalse(group.copy(pending = listOf(request, request)).allows(accept))
    assertFalse(group.copy(pending = listOf(request.copy(userId = member.userId))).allows(accept))
    assertFalse(group.copy(joinPolicy = GroupJoinPolicy.OPEN).allows(accept))
    assertFalse(group.allows(accept.copy(applicationId = 0L)))
  }

  @Test
  fun revokedOrInconsistentMembershipDisablesActions() {
    listOf(
      group.copy(dissolved = true),
      group.copy(myRole = GroupRole.UNKNOWN),
      group.copy(viewerId = member.userId),
      group.copy(ownerId = member.userId),
      group.copy(members = listOf(member)),
      group.copy(members = listOf(owner, owner, member))
    ).forEach {
      assertFalse(it.hasAccess())
      assertFalse(it.allows(accept))
      assertFalse(it.allows(GroupAction.Mute(true)))
      assertFalse(it.allows(GroupAction.Leave))
      assertFalse(it.allows(GroupAction.Dissolve))
    }
  }
}
