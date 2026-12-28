package com.roy.android.ripple.modules.group

import android.graphics.Bitmap
import com.roy.android.ripple.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.onEmpty
import kotlinx.coroutines.launch
import java.util.UUID

internal sealed class GroupRow(val key: String) {
  data class Header(
    val groupId: Int,
    val name: String,
    val policy: GroupJoinPolicy,
    val description: String = "",
    val photo: Bitmap? = null
  ) : GroupRow("header")
  data object Edit : GroupRow("edit")
  data class Status(val message: Int, val retry: Boolean = false) : GroupRow("status")
  data class Mute(val muted: Boolean, val busy: Boolean) : GroupRow("mute")
  data class Section(val title: Int, val count: Int) : GroupRow("section/$title")
  data class Applicant(val request: GroupJoinRequest, val busy: Boolean) : GroupRow("request/${request.applicationId}")
  data class Member(val person: GroupMember, val self: Boolean, val remark: String? = null, val photo: Bitmap? = null) : GroupRow("member/${person.userId}") {
    val displayName get() = remark?.takeIf { it.isNotBlank() } ?: person.nickname
  }
  data class Exit(val owner: Boolean, val busy: Boolean) : GroupRow("exit")
}

internal fun memberColumns(width: Int, cell: Int) = (width / cell.coerceAtLeast(1)).coerceIn(1, 8)

internal fun List<GroupRow>.memberIndex(userId: Int) = indexOfFirst { it is GroupRow.Member && it.person.userId == userId }

internal class GroupDetailPresenter(
  val groupId: Int,
  private val groupName: String,
  private val repository: GroupRepository?
) {
  interface View {
    fun render(rows: List<GroupRow>)
    fun profile(userId: Int)
    fun failed()
    fun exited()
    suspend fun confirmExit(name: String, owner: Boolean): Int
    suspend fun review(request: GroupJoinRequest): Int
  }

  companion object {
    const val CANCEL = 0
    const val CONFIRM = 1
    const val DECLINE = 2
  }

  private var scope: CoroutineScope? = null
  private var observation: Job? = null
  private var current: GroupDetails? = null
  private var busy = false

  init {
    require(0 < groupId)
  }

  fun start(view: View) {
    stop()
    scope = MainScope()
    observe(view)
  }

  fun stop() {
    val active = scope
    scope = null
    active?.cancel()
    observation = null
    current = null
    busy = false
  }

  private fun observe(view: View) {
    val active = scope ?: return
    observation?.cancel()
    val source = repository
    if (null == source) {
      status(view, R.string.group_unavailable)
      return
    }
    // StateFlow can supply the current roster before the host resolves a shared return.
    var received = false
    observation = active.launch(start = CoroutineStart.UNDISPATCHED) {
      flow<GroupDetails> {
        emitAll(source.observe(groupId))
      }.onEmpty {
        status(view, R.string.group_load_failed, retry = true)
      }.catch {
        currentCoroutineContext().ensureActive()
        status(view, R.string.group_load_failed, retry = true)
      }.collect { details ->
        currentCoroutineContext().ensureActive()
        received = true
        when {
          groupId != details.groupId  -> status(view, R.string.group_load_failed, retry = true)
          details.dissolved           -> status(view, R.string.group_dissolved)
          !details.hasAccess()        -> status(view, R.string.group_no_access, retry = true)
          else                        -> {
            current = details
            render(view, details)
          }
        }
      }
    }
    if (!received && (observation?.isActive ?: false)) {
      status(view, R.string.group_loading)
    }
  }

  private fun status(view: View, message: Int, retry: Boolean = false) {
    current = null
    view.render(listOf(GroupRow.Header(groupId, groupName, GroupJoinPolicy.UNKNOWN), GroupRow.Status(message, retry)))
  }

  private fun render(view: View, details: GroupDetails) {
    val rows = mutableListOf<GroupRow>()
    rows.add(GroupRow.Header(groupId, details.name.ifBlank { groupName }, details.joinPolicy, details.description, details.photo))
    if (GroupRole.OWNER == details.myRole) {
      rows.add(GroupRow.Edit)
    }
    rows.add(GroupRow.Mute(details.muted, busy))
    if (details.canReview()) {
      val requests = details.reviewable()
      rows.add(GroupRow.Section(R.string.group_requests, requests.size))
      requests.forEach { rows.add(GroupRow.Applicant(it, busy)) }
    }
    rows.add(GroupRow.Section(R.string.group_members, details.members.size))
    details.members.forEach { rows.add(GroupRow.Member(it, details.viewerId == it.userId)) }
    rows.add(GroupRow.Exit(GroupRole.OWNER == details.myRole, busy))
    view.render(rows)
  }

  fun select(view: View, row: GroupRow) {
    val active = scope ?: return
    if (busy) {
      return
    }
    if (row is GroupRow.Status && row.retry && null == current) {
      observe(view)
      return
    }
    val details = current ?: return
    if (row is GroupRow.Member && row.person in details.members) {
      view.profile(row.person.userId)
      return
    }
    val source = repository ?: return
    if (!actionable(details, row)) {
      return
    }
    busy = true
    render(view, details)
    active.launch {
      try {
        val action = confirmed(view, row, details) ?: return@launch
        currentCoroutineContext().ensureActive()
        // A confirmation may outlive a membership change or a decision on another device.
        val latest = current ?: return@launch
        if (latest.viewerId != details.viewerId || !actionable(latest, row) || !latest.allows(action)) {
          return@launch
        }
        source.execute(groupId, action, UUID.randomUUID())
        currentCoroutineContext().ensureActive()
        if (GroupAction.Leave == action || GroupAction.Dissolve == action) {
          view.exited()
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        view.failed()
      } finally {
        if (scope === active) {
          busy = false
          current?.let { render(view, it) }
        }
      }
    }
  }

  private fun actionable(details: GroupDetails, row: GroupRow): Boolean = when (row) {
    is GroupRow.Mute      -> details.muted == row.muted
    is GroupRow.Applicant -> details.canReview() && row.request == details.request(row.request.applicationId)
    is GroupRow.Exit      -> row.owner == (GroupRole.OWNER == details.myRole)
    else                  -> false
  }

  private suspend fun confirmed(view: View, row: GroupRow, details: GroupDetails): GroupAction? = when (row) {
    is GroupRow.Mute      -> GroupAction.Mute(!row.muted)
    is GroupRow.Applicant -> when (view.review(row.request)) {
      CONFIRM -> GroupAction.DecideJoin(row.request.applicationId, true)
      DECLINE -> GroupAction.DecideJoin(row.request.applicationId, false)
      else    -> null
    }
    is GroupRow.Exit      -> {
      val result = view.confirmExit(details.name.ifBlank { groupName }, row.owner)
      when {
        CONFIRM != result -> null
        row.owner         -> GroupAction.Dissolve
        else              -> GroupAction.Leave
      }
    }
    else                  -> null
  }
}
