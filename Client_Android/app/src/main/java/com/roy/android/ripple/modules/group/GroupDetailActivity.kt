package com.roy.android.ripple.modules.group

import android.app.AlertDialog
import android.view.View
import android.widget.Toast
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.CompletableDeferred

internal class GroupDetailActivity(
  groupId: Int,
  groupName: String,
  repository: GroupRepository?,
  private val onExit: (Int) -> Unit,
  private val chat: ChatPresenter
) : BaseActivity<GroupDetailPresenter>(), GroupDetailPresenter.View {
  override val route = RippleRoutes.groupDetails(groupId)
  override val presenter = GroupDetailPresenter(groupId, groupName, repository)
  override val titleRes = R.string.group_details

  private val rows = GroupDetailAdapter { presenter.select(this, it) }
  private lateinit var list: RecyclerView
  private var dialog: AlertDialog? = null

  override fun createBody(): View {
    list = RecyclerView(context).apply {
      this.layoutManager = LinearLayoutManager(context)
      this.adapter = rows
      this.clipToPadding = false
      this.setPadding(0, 0, 0, 16.dpi)
      this.setBackgroundColor(context.palette().background)
    }
    return list
  }

  override fun onStart() {
    presenter.start(this)
  }

  override fun onStop() {
    presenter.stop()
    dialog?.dismiss()
    dialog = null
  }

  override fun onDestroy() {
    list.adapter = null
  }

  override fun render(rows: List<GroupRow>) {
    this.rows.submitList(rows)
  }

  override fun profile(userId: Int) {
    presentActivity(ProfileActivity(userId, chat))
  }

  override fun failed() {
    Toast.makeText(context, R.string.group_action_failed, Toast.LENGTH_SHORT).show()
  }

  override fun exited() {
    if (finish()) {
      onExit(presenter.groupId)
    }
  }

  override suspend fun confirmExit(name: String, owner: Boolean): Int {
    val action = if (owner) { R.string.group_dissolve } else { R.string.group_leave }
    val message = if (owner) { R.string.group_dissolve_confirm } else { R.string.group_leave_confirm }
    return AlertDialog.Builder(context)
      .setTitle(action)
      .setMessage(context.getString(message, name))
      .await(action)
  }

  override suspend fun review(request: GroupJoinRequest): Int {
    val name = request.nickname.ifBlank { request.userId.toString() }
    return AlertDialog.Builder(context)
      .setTitle(R.string.group_review)
      .setMessage(context.getString(R.string.group_review_confirm, name, request.userId.toString()))
      .await(R.string.group_accept, R.string.group_decline)
  }

  private suspend fun AlertDialog.Builder.await(positive: Int, decline: Int? = null): Int {
    val host = context.themeHost()
    if (host.isFinishing || host.isDestroyed || !list.isAttachedToWindow || !list.hasWindowFocus()) {
      return GroupDetailPresenter.CANCEL
    }
    val result = CompletableDeferred<Int>()
    if (null != decline) {
      setNeutralButton(decline) { _, _ -> result.complete(GroupDetailPresenter.DECLINE) }
    }
    val window = setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(positive) { _, _ -> result.complete(GroupDetailPresenter.CONFIRM) }
      .setOnDismissListener { result.complete(GroupDetailPresenter.CANCEL) }
      .show()
    dialog = window
    try {
      return result.await()
    } finally {
      if (dialog === window) {
        dialog = null
      }
      window.dismiss()
    }
  }
}
