package com.roy.android.ripple.modules.group

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build
import android.view.View
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.recyclerview.widget.GridLayoutManager
import androidx.recyclerview.widget.SimpleItemAnimator
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.notifications.NoticeTab
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.ProfileOrigin
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.scan.QRCodeActivity
import com.roy.android.ripple.modules.scan.RippleCode
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ProfileAvatar
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.CompletableDeferred
import kotlin.math.roundToInt

internal class GroupDetailActivity(
  group: ChatTarget.Group,
  private val chat: ChatPresenter
) : BaseActivity<GroupDetailPresenter>(), GroupDetailPresenter.View, ChatPresenter.View {
  var onExit: ((Int) -> Unit)? = null
  override val route = RippleRoutes.groupDetails(group.id)
  override val presenter = GroupDetailPresenter(group.id, group.name, group.repository)
  override val titleRes = R.string.group_details

  private val rows = GroupDetailAdapter().apply {
    this.onSelect = { row ->
      if (row is GroupRow.Header) {
        copyGroupId()
      } else if (GroupRow.Edit == row) {
        editor()?.let { presentActivity(it) }
      } else {
        presenter.select(this@GroupDetailActivity, row)
      }
    }
  }
  private lateinit var list: RecyclerListView
  private var content = emptyList<GroupRow>()
  private var contacts = emptyList<ContactReply.Contact>()
  private var profiles = emptyMap<Int, UserProfile>()
  private var dialog: AlertDialog? = null

  fun editor(): GroupCreateActivity? {
    val room = chat.groups.threads[presenter.groupId] ?: return null
    val form = chat.groups.creation
    if (chat.userId != room.owner || (form.busy && form.editing != room.id)) {
      return null
    }
    form.edit(room)
    return GroupCreateActivity(chat)
  }

  fun qrCode() = QRCodeActivity(RippleCode(RippleCode.Kind.GROUP, presenter.groupId), chat.activeAddress())

  override fun configureActionbar() {
    super.configureActionbar()
    actionbar.action(R.id.bar_action, R.drawable.ic_qr_code, context.getString(R.string.qr_group)) {
      presentActivity(qrCode())
    }
  }

  override fun createBody(): View {
    val metrics = context.resources.displayMetrics
    val cell = maxOf(80.dpi, (64.dpi * context.resources.configuration.fontScale).roundToInt())
    val grid = GridLayoutManager(context, memberColumns(metrics.widthPixels, cell))
    grid.spanSizeLookup = object : GridLayoutManager.SpanSizeLookup() {
      override fun getSpanSize(position: Int) = if (rows.currentList.getOrNull(position) is GroupRow.Member) { 1 } else { grid.spanCount }
    }
    list = RecyclerListView(context).apply {
      this.layoutManager = grid
      (this.itemAnimator as? SimpleItemAnimator)?.supportsChangeAnimations = false
      this.addOnLayoutChangeListener { _, left, _, right, _, oldLeft, _, oldRight, _ ->
        if (right - left != oldRight - oldLeft) {
          grid.spanCount = memberColumns(right - left, cell)
        }
      }
      this.adapter = rows
      this.clipToPadding = false
      this.setPadding(0, 0, 0, 16.dpi)
      this.setBackgroundColor(context.palette().background)
    }
    // The header holder only exists after the first RecyclerView layout.
    actionbar.profileAvatar = ProfileAvatar(-presenter.groupId, list) { holder(0)?.avatar }
    return list
  }

  override fun onStart() {
    chat.attach(this)
    presenter.start(this)
  }

  override fun onStop() {
    // Capture the attached header before ActivityLayout removes the outgoing list.
    actionbar.profileAvatar?.captureReturn()
    presenter.stop()
    chat.detach(this)
    content = emptyList()
    contacts = emptyList()
    profiles = emptyMap()
    dialog?.dismiss()
    dialog = null
  }

  override fun onDestroy() {
    list.adapter = null
  }

  override fun render(rows: List<GroupRow>) {
    content = rows
    if (chat.resumed && rows.any { it is GroupRow.Applicant }) {
      chat.notifications.let { center ->
        val visible = center.entries(chat).filter { it.group == presenter.groupId }
        center.viewed(visible, NoticeTab.GROUPS)
      }
    }
    actionbar.findReturnAvatar = { id ->
      val index = rows.memberIndex(id)
      if (0 > index) { null } else { holder(index)?.avatar }
    }
    showMembers()
  }

  override fun render(state: ChatState) {
    if (contacts !== chat.contacts.contacts || profiles !== state.profiles.entries) {
      contacts = chat.contacts.contacts
      profiles = state.profiles.entries
      if (content.isNotEmpty()) {
        showMembers()
      }
    }
  }

  private fun showMembers() {
    // Project private remarks locally. The repository still validates the original public member.
    val remarks = contacts.filter { !it.pending && it.remark.isNotBlank() }.associate { it.id to it.remark }
    rows.submitList(content.map { row ->
      if (row is GroupRow.Member) {
        val id = row.person.userId
        row.copy(remark = remarks[id], photo = profiles[id]?.photo)
      } else {
        row
      }
    })
  }

  private fun copyGroupId() {
    val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return
    clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.group_details), presenter.groupId.toString()))
    if (Build.VERSION_CODES.TIRAMISU > Build.VERSION.SDK_INT) {
      Toast.makeText(context, R.string.group_copied, Toast.LENGTH_SHORT).show()
    }
  }

  private fun holder(position: Int) = list.findViewHolderForAdapterPosition(position) as? GroupDetailAdapter.Holder

  override fun profile(userId: Int) {
    val profile = ProfileActivity(userId, chat, ProfileOrigin.GROUP)
    val index = rows.currentList.memberIndex(userId)
    if (0 <= index) {
      profile.actionbar.avatarOrigin = holder(index)?.avatar?.origin(userId)
    }
    presentActivity(profile)
  }

  override fun failed() {
    Toast.makeText(context, R.string.group_action_failed, Toast.LENGTH_SHORT).show()
  }

  override fun exited() {
    if (finish()) {
      onExit?.invoke(presenter.groupId)
    }
  }

  override suspend fun confirmExit(name: String, owner: Boolean): Int {
    val action = if (owner) { R.string.group_dissolve } else { R.string.group_leave }
    val message = if (owner) { R.string.group_dissolve_confirm } else { R.string.group_leave_confirm }
    return rippleDialog(context)
      .setTitle(action)
      .setMessage(context.getString(message, name))
      .await(action)
  }

  override suspend fun review(request: GroupJoinRequest): Int {
    val id = context.getString(R.string.public_id, request.userId.toString())
    val name = request.nickname.ifBlank { context.getString(R.string.profile_name_unavailable) }
    return rippleDialog(context)
      .setTitle(R.string.group_review)
      .setMessage(context.getString(R.string.group_review_confirm, name, id))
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
