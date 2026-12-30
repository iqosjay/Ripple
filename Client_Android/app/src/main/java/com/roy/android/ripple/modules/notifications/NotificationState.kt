package com.roy.android.ripple.modules.notifications

import androidx.annotation.DrawableRes
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.group.GroupJoinRequest
import com.roy.android.ripple.modules.group.GroupThread

internal data class SecurityNotice(
  val id: String,
  val title: String,
  val description: String,
  val pending: Boolean,
  @param:DrawableRes val icon: Int,
  val timeMs: Long,
  val action: Boolean = false
)

internal enum class NoticeTab {
  ALL, FRIENDS, GROUPS, SECURITY
}

internal enum class NoticeStatus {
  INCOMING, WAITING, ACCEPTED, DECLINED, CONNECTED, SECURITY
}

internal data class Notice(
  val key: String,
  val tab: NoticeTab,
  val status: NoticeStatus,
  val title: String,
  val subject: Int = 0,
  val application: Long = 0L,
  val group: Int = 0,
  val groupName: String = "",
  val security: SecurityNotice? = null,
  val timeMs: Long = 0L
) {
  val pending get() = NoticeStatus.INCOMING == status || (security?.let { it.pending && it.action } ?: false)
  val alerts get() = pending || NoticeStatus.CONNECTED == status || false == security?.pending
  val seenId get() = "$key/${status.name}/$pending"

  companion object {
    fun friend(application: Long, id: Int, name: String, status: NoticeStatus) =
      Notice("friend/$application", NoticeTab.FRIENDS, status, name, id, application)

    fun group(room: GroupThread, request: GroupJoinRequest, status: NoticeStatus) =
      Notice("group/${room.id}/${request.applicationId}", NoticeTab.GROUPS, status, request.nickname,
        request.userId, request.applicationId, room.id, room.name)

    fun security(entry: SecurityNotice) = Notice("security/${entry.id}", NoticeTab.SECURITY,
      NoticeStatus.SECURITY, entry.title, security = entry, timeMs = entry.timeMs)
  }
}

// A dot keeps pending approvals discoverable without treating a viewed request as unread.
internal data class NoticeSummary(val unread: Set<String>, val pending: Boolean) {
  val badge get() = when {
    unread.isNotEmpty() -> unread.size
    pending             -> -1
    else                -> 0
  }
}

// Owned by one authenticated session. Names and action outcomes never go into preferences.
internal class NotificationState(initial: Set<String>, private val save: (Set<String>) -> Unit) {
  private val seen = initial.toMutableSet()
  private val recent = linkedMapOf<String, Notice>()
  var selectedTab = NoticeTab.ALL
  private var incoming = emptySet<String>()

  fun incomingRequest(notices: List<SecurityNotice>): String? {
    val active = notices.filter { it.pending && it.action }
    val next = active.firstOrNull { it.id !in incoming && Notice.security(it).seenId !in seen }
    incoming = active.mapTo(mutableSetOf()) { it.id }
    return next?.id
  }

  fun friendDecision(record: ContactReply.Contact, status: NoticeStatus) {
    remember(Notice.friend(record.applicationId, record.id, record.nickname, status))
  }

  fun groupDecision(room: GroupThread, request: GroupJoinRequest, accept: Boolean) {
    remember(Notice.group(room, request, if (accept) { NoticeStatus.ACCEPTED } else { NoticeStatus.DECLINED }))
  }

  private fun remember(event: Notice) {
    recent[event.key] = event.copy(timeMs = System.currentTimeMillis())
    if (60 < recent.size) {
      recent.remove(recent.keys.first())
    }
  }

  fun entries(chat: ChatPresenter): List<Notice> = buildList<Notice> {
    chat.securityNotices.mapTo(this) { Notice.security(it) }
    for (person in chat.contacts.contacts) {
      if (person.pending && 0 < person.applicationId) {
        val status = if (person.incoming) { NoticeStatus.INCOMING } else { NoticeStatus.WAITING }
        add(Notice.friend(person.applicationId, person.id, person.nickname, status))
      }
    }
    for (room in chat.groups.threads.values) {
      if (chat.userId == room.owner && room.applications.isNotEmpty()) {
        for (request in room.details(chat.userId).reviewable()) {
          add(Notice.group(room, request, NoticeStatus.INCOMING))
        }
      }
    }
    recent.values.filterTo(this) { 0 == it.group || chat.groups.threads[it.group]?.owner == chat.userId }
  }.distinctBy { it.key }

  fun summary(entries: List<Notice>): NoticeSummary {
    val unread = entries.filter { it.alerts && it.seenId !in seen }.mapTo(mutableSetOf()) { it.seenId }
    return NoticeSummary(unread, entries.any { it.pending })
  }

  fun viewed(entries: List<Notice>, tab: NoticeTab) {
    val visible = entries.filter { it.alerts && (NoticeTab.ALL == tab || tab == it.tab) }
    if (seen.addAll(visible.map { it.seenId })) {
      // Allow missing sources on startup. Only trim older identifiers when the cache is large.
      if (2048 < seen.size) {
        seen.retainAll(entries.mapTo(hashSetOf()) { it.seenId })
      }
      save(seen.toSet())
    }
  }
}
