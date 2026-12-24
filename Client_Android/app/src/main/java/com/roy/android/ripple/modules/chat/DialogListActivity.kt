package com.roy.android.ripple.modules.chat

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.about.AboutActivity
import com.roy.android.ripple.modules.about.LicensesActivity
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.ThemeActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.MenuDrawable

internal class DialogListActivity(
  override val presenter: ChatPresenter,
  private val openDrawer: () -> Unit,
  private val choose: (MediaChoice) -> Unit,
  private val updateProfile: (UserProfile?) -> Unit
) :
  BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.DIALOGS
  override val titleRes = R.string.app_brand

  private lateinit var empty: TextView
  private lateinit var list: RecyclerView
  private var latest: ChatState? = null
  private lateinit var notice: ChatNotice
  private val dialogs = DialogListAdapter { presenter.privateChat(context)?.let(::openChat) }

  fun openChat(target: ChatTarget) {
    if (presenter.signedIn) {
      presenter.selectedGroup = target as? ChatTarget.Group
      presentActivity(ChatActivity(presenter, target, choose))
    }
  }

  fun openProfile() {
    if (presenter.signedIn && 0 < presenter.userId) {
      presentActivity(ProfileActivity(presenter.userId, presenter))
    }
  }

  fun openSettings() = presentActivity(SettingsActivity())
  fun openAbout() = presentActivity(AboutActivity())
  fun openLicenses() = presentActivity(LicensesActivity())
  fun openTheme() = presentActivity(ThemeActivity())
  fun openDebug(activity: DebugActivity) = presentActivity(activity)

  override fun configureActionbar() {
    actionbar.let { bar ->
      bar.navigation(MenuDrawable.Icon.MENU, context.getString(R.string.bar_open_drawer), openDrawer)
      bar.searchBackDescription = context.getString(R.string.back)
      bar.enableSearch(
        R.id.bar_action,
        context.getString(R.string.bar_search),
        context.getString(R.string.bar_search_hint),
        context.getString(R.string.bar_search_clear),
        context.getString(R.string.bar_search_close)
      )
      bar.onSearchChanged = { latest?.let(::filter) }
    }
  }

  override fun createBody(): View {
    notice = ChatNotice(context, presenter::retry)
    empty = TextView(context).apply {
      this.isVisible = false
      this.gravity = Gravity.CENTER
      this.setPadding(0, 32.dpi, 0, 0)
      this.setText(R.string.bar_search_empty)
      this.setTextColor(context.palette().muted)
    }
    list = RecyclerView(context).apply {
      this.layoutManager = LinearLayoutManager(context)
      this.adapter = dialogs
      this.itemAnimator = null
    }
    actionbar.rowAvatar = { (list.findViewHolderForAdapterPosition(0) as? DialogListAdapter.Holder)?.avatar }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      this.addView(empty, MATCH_PARENT, WRAP_CONTENT)
      this.addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  override fun onStart() {
    presenter.selectedGroup = null
    presenter.attach(this)
  }

  override fun onStop() {
    presenter.detach(this)
    notice.finishAnimation()
  }

  override fun onDestroy() {
    actionbar.rowAvatar = null
    list.adapter = null
  }

  override fun render(state: ChatState) {
    latest = state
    updateProfile(state.profiles.entries[state.userId])
    val title = context.getString(if (state.connecting) { R.string.chat_connecting } else { titleRes })
    if (title != actionbar.title) {
      actionbar.title = title
    }
    if (state.connecting) {
      notice.hideImmediately()
    } else {
      notice.render(state)
    }
    filter(state)
  }

  private fun filter(state: ChatState) {
    val query = actionbar.searchText.trim()
    val peer = demoPeer(state.userId)
    val profile = peer?.let { state.profiles.entries[it] }
    val name = peer?.let { profile?.name ?: context.getString(demoName(it)) }.orEmpty()
    val items = if (null != peer && (name.contains(query, ignoreCase = true) || peer.toString().contains(query))) {
      listOf(DialogSummary(state.userId, peer, state.messages.lastOrNull(), presenter.draft, state.visibleUnread, profile))
    } else {
      emptyList()
    }
    empty.isVisible = items.isEmpty()
    empty.setText(if (query.isEmpty()) { R.string.chat_no_dialogs } else { R.string.bar_search_empty })
    dialogs.submitList(items)
  }
}
