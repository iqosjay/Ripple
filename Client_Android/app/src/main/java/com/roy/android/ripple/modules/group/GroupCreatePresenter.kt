package com.roy.android.ripple.modules.group

import com.roy.android.ripple.R
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.profile.validNickname

internal fun validGroupName(value: String) = validNickname(value.trim())

internal fun validGroupDescription(value: String): Boolean {
  if (256 < value.codePointCount(0, value.length)) {
    return false
  }
  var index = 0
  while (index < value.length) {
    val code = value.codePointAt(index)
    if (('\n'.code != code && Character.isISOControl(code)) || code in 0xD800..0xDFFF || 0x061C == code ||
      code in 0x200E..0x200F || code in 0x2028..0x202E || code in 0x2066..0x206F) {
      return false
    }
    index += Character.charCount(code)
  }
  return true
}

// The account owns the draft and outstanding operation. A recreated view must not send it again.
internal class GroupCreatePresenter(private val enqueue: (GroupCall) -> Unit) {
  var editing = 0
    private set
  var approval = true
  var removeAvatar = false
  var submitted = false
  private var originalName = ""
  private var originalApproval = true

  fun edit(room: GroupThread) {
    if (editing == room.id || busy) {
      return
    }
    reset()
    editing = room.id
    name = room.name
    originalName = name
    approval = GroupJoinPolicy.APPROVAL == room.policy
    originalApproval = approval
  }

  var name = ""
  var description = ""
  var number = ""
  var avatar: ChatAttachment? = null
  var joining = false
  var error = 0
  private var pending: GroupCall? = null
  var destination = 0
    private set
  val busy get() = null != pending || 0 < destination

  // Leaving the form does not cancel a write that may already have reached the server.
  // A late response still refreshes the room, but must never navigate a different form.
  fun leave() {
    pending = null
    reset()
  }

  fun preview(call: GroupCall) = if (pending === call) { avatar?.preview } else { null }

  fun reset() {
    if (null != pending) {
      return
    }
    editing = 0
    approval = true
    submitted = false
    removeAvatar = false
    name = ""
    description = ""
    number = ""
    avatar = null
    joining = false
    error = 0
    destination = 0
  }

  fun submit(online: Boolean, memberships: Set<Int>) {
    if (busy) {
      return
    }
    val id = if (joining) { number.trim().toIntOrNull() ?: 0 } else { 0 }
    val details = description.trim()
    error = when {
      joining && 0 >= id                              -> R.string.group_number_hint
      !joining && !validGroupName(name)               -> R.string.group_name_hint
      !joining && !validGroupDescription(details)     -> R.string.group_description_error
      joining && id in memberships                    -> 0
      !online                                         -> R.string.server_network_error
      else                                            -> 0
    }
    if (0 != error) {
      return
    }
    if (joining && id in memberships) {
      destination = id
      return
    }
    val policy = if (approval) { GroupReply.APPROVAL } else { GroupReply.OPEN }
    val call = if (0 < editing) {
      val changePhoto = null != avatar || removeAvatar
      if (!changePhoto && originalName == name.trim() && approval == originalApproval) {
        destination = editing
        return
      }
      GroupCall(
        GroupReply.UPDATE, editing, name.trim().takeUnless { originalName == it }.orEmpty(), newOperationId(),
        avatar = avatar?.data ?: byteArrayOf(), changeAvatar = changePhoto, policy = if (approval == originalApproval) { 0 } else { policy }
      )
    } else if (joining) {
      GroupCall(GroupReply.JOIN, id, operation = newOperationId())
    } else {
      GroupCall(GroupReply.CREATE, text = name.trim(), operation = newOperationId(), description = details, avatar = avatar?.data ?: byteArrayOf(), policy = policy)
    }
    submitted = false
    pending = call
    enqueue(call)
  }

  fun complete(call: GroupCall, result: GroupReply) {
    if (pending !== call) {
      return
    }
    pending = null
    if (RippleClient.OK == result.status && 0 < result.groupId) {
      if (result.pending) {
        submitted = true
        return
      }
      destination = result.groupId
      return
    }
    error = when (result.status) {
      RippleClient.NOT_FOUND   -> R.string.group_not_found
      RippleClient.UNSUPPORTED -> if (call.description.isNotEmpty() || call.avatar.isNotEmpty()) {
        R.string.group_profile_unsupported
      } else {
        R.string.group_unsupported
      }
      else                     -> R.string.group_action_failed
    }
  }

  fun listed(ids: Set<Int>): Boolean {
    if (0 < destination && destination !in ids) {
      destination = 0
      error = R.string.group_no_access
      return true
    }
    return false
  }
}
