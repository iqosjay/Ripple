package com.roy.android.ripple.modules.group

import android.net.Uri
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.GroupReply
import com.roy.android.ripple.modules.chat.ChatAttachment
import com.roy.android.ripple.modules.chat.GroupCall
import com.roy.android.ripple.modules.chat.newOperationId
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
  var name = ""
  var description = ""
  var number = ""
  var avatar: ChatAttachment? = null
  var avatarSource: Uri? = null
  var joining = false
  var error = 0
  private var pending: GroupCall? = null
  var destination = 0
    private set
  val busy get() = null != pending || 0 < destination

  fun reset() {
    if (null != pending) {
      return
    }
    name = ""
    description = ""
    number = ""
    avatar = null
    avatarSource = null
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
    val call = if (joining) {
      GroupCall(GroupReply.JOIN, id, operation = newOperationId())
    } else {
      GroupCall(GroupReply.CREATE, text = name.trim(), operation = newOperationId(), description = details, avatar = avatar?.data ?: byteArrayOf())
    }
    pending = call
    enqueue(call)
  }

  fun complete(call: GroupCall, result: GroupReply) {
    if (pending !== call) {
      return
    }
    pending = null
    if (RippleClient.OK == result.status && 0 < result.groupId) {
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
      else                   -> R.string.group_action_failed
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
