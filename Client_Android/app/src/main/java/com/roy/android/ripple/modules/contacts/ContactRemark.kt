package com.roy.android.ripple.modules.contacts

import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.modules.profile.validNickname

// The public profile belongs to the peer. Only the current account's contact edge owns this label.
internal fun ContactReply.Contact.canSetRemark() = !pending && 1 < id

internal fun String.idQuery(): String {
  if (1 < length && startsWith('@') && drop(1).all { it in '0'..'9' }) {
    return substring(1)
  }
  return this
}

internal fun ContactReply.Contact.matchesContact(query: String) =
  nickname.contains(query, ignoreCase = true) || profile.nickname.contains(query, ignoreCase = true) || id.toString().contains(query.idQuery())

internal fun normalizeRemark(value: String): String? = value.trim().takeIf { it.isEmpty() || validNickname(it) }
