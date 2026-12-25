package com.roy.android.ripple.modules.chat

import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.DemoClient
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
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class DialogListActivity(
  override val presenter: ChatPresenter,
  private val openDrawer: () -> Unit,
  private val menuChanged: () -> Unit,
  private val choose: (MediaChoice) -> Unit,
  private val updateProfile: (UserProfile?) -> Unit
) :
  BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.DIALOGS
  override val titleRes = R.string.app_brand

  private lateinit var menu: FloatingMenu
  private val scope = MainScope()
  private var prompt: Job? = null
  private var selectedKey = 0
  private var entering = 0
  private lateinit var list: RecyclerListView
  private var latest: ChatState? = null
  private lateinit var notice: ChatNotice
  private val dialogs = DialogListAdapter { row ->
    if (null == row.groupName) {
      presenter.privateChat(context)?.let(::openChat)
    } else {
      presenter.groups.threads[row.peerId]?.let(::openGroup)
    }
  }

  val menuExpanded get() = menu.expanded
  fun collapseMenu() = menu.collapse()

  fun searchChanged() {
    menu.setAvailable(!actionbar.searchOpen)
  }

  private fun openGroup(room: GroupThread) {
    openChat(ChatTarget.Group(room.id, room.name, presenter.groups))
  }

  private fun startGroup() {
    if (null != prompt || !presenter.signedIn) {
      return
    }
    prompt = scope.launch {
      try {
        val input = GroupEntry(context)
        if (GroupEntry.OK != input.await()) {
          return@launch
        }
        val existing = presenter.groups.threads[input.id]
        if (null != existing) {
          openGroup(existing)
          return@launch
        }
        if (!(latest?.online ?: false)) {
          Toast.makeText(context, R.string.server_network_error, Toast.LENGTH_SHORT).show()
          return@launch
        }
        val result = presenter.groups.enter(input.name, input.id)
        if (DemoClient.OK == result.status) {
          entering = result.groupId
          latest?.let(::filter)
        } else {
          val message = when (result.status) {
            DemoClient.NOT_FOUND   -> R.string.group_not_found
            DemoClient.UNSUPPORTED -> R.string.group_unsupported
            else                   -> R.string.group_action_failed
          }
          Toast.makeText(context, message, Toast.LENGTH_LONG).show()
        }
      } finally {
        prompt = null
      }
    }
  }

  fun openChat(target: ChatTarget) {
    if (presenter.signedIn) {
      presenter.selectedGroup = target as? ChatTarget.Group
      selectedKey = if (target is ChatTarget.Group) { -target.id } else { target.id }
      presentActivity(ChatActivity(presenter, target, choose))
    }
  }

  fun openProfile() {
    if (presenter.signedIn && 0 < presenter.userId) {
      presentActivity(ProfileActivity(presenter.userId, presenter))
    }
  }

  fun openContacts() {
    if (presenter.signedIn) {
      presentActivity(ContactsActivity(presenter, choose))
    }
  }

  fun openSettings() = presentActivity(SettingsActivity())
  fun openAbout() = presentActivity(AboutActivity())
  fun openLicenses() = presentActivity(LicensesActivity())
  fun openTheme() = presentActivity(ThemeActivity())
  fun openDebug(activity: DebugActivity) = presentActivity(activity)

  override fun configureActionbar() {
    actionbar.let { bar ->
      bar.navigation(MenuDrawable.Icon.MENU, context.getString(R.string.bar_open_drawer)) {
        menu.reset()
        openDrawer()
      }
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
    val colors = context.palette()
    list = RecyclerListView(context).apply {
      this.isEmptyViewEnabled = false
      this.clipToPadding = false
      this.setPadding(0, 0, 0, 88.dpi)
      this.layoutManager = LinearLayoutManager(context)
      this.addItemDecoration(DialogListAdapter.Divider(colors))
      this.adapter = dialogs
      this.itemAnimator = null
    }
    val body = FrameLayout(context).apply {
      this.addView(list, MATCH_PARENT, MATCH_PARENT)
    }
    menu = FloatingMenu(body, list, menuChanged, {
      presentActivity(ContactsActivity(presenter, choose, adding = true))
    }, ::startGroup)
    actionbar.rowAvatar = {
      val index = dialogs.currentList.indexOfFirst { it.key == selectedKey }
      if (0 > index) {
        null
      } else {
        (list.findViewHolderForAdapterPosition(index) as? DialogListAdapter.Holder)?.avatar
      }
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      this.addView(body, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  override fun onStart() {
    presenter.selectedGroup = null
    presenter.groups.select(0)
    presenter.attach(this)
  }

  override fun onStop() {
    entering = 0
    prompt?.cancel()
    prompt = null
    menu.reset()
    presenter.detach(this)
    notice.finishAnimation()
  }

  override fun onDestroy() {
    scope.cancel()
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
    val items = mutableListOf<DialogSummary>()
    if (null != peer && (name.contains(query, ignoreCase = true) || peer.toString().contains(query))) {
      items.add(DialogSummary(state.userId, peer, state.messages.lastOrNull(), presenter.draft, state.visibleUnread, profile))
    }
    for (group in presenter.groups.threads.values) {
      if (group.name.contains(query, ignoreCase = true) || group.id.toString().contains(query)) {
        items.add(DialogSummary(state.userId, group.id, group.messages.lastOrNull(), presenter.groups.draft(group.id), 0, null, group.name))
      }
    }
    items.sortByDescending { it.last?.time ?: 0 }
    searchChanged()
    list.let {
      it.isEmptyViewEnabled = !state.connecting && items.isEmpty()
      it.emptyState = if (query.isBlank()) {
        RecyclerListView.EmptyState(
          R.drawable.chat_camp, context.getText(R.string.chat_no_dialogs), context.getText(R.string.list_dialogs_hint), illustration = true
        )
      } else {
        RecyclerListView.EmptyState(
          R.drawable.ic_bar_search, context.getText(R.string.bar_search_empty), context.getText(R.string.list_search_hint)
        )
      }
    }
    dialogs.submitList(items) {
      val room = presenter.groups.threads[entering] ?: return@submitList
      entering = 0
      openGroup(room)
    }
  }
}
