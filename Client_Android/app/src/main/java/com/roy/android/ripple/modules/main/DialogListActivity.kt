package com.roy.android.ripple.modules.main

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
import com.roy.android.ripple.modules.about.AboutActivity
import com.roy.android.ripple.modules.about.LicensesActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.chat.ChatViewCache
import com.roy.android.ripple.modules.chat.composer.MediaChoice
import com.roy.android.ripple.modules.chat.connecting
import com.roy.android.ripple.modules.chat.friendChat
import com.roy.android.ripple.modules.contacts.ContactsActivity
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.group.GroupCreateActivity
import com.roy.android.ripple.modules.group.GroupThread
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.scan.RippleCode
import com.roy.android.ripple.modules.scan.ScanActivity
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.ThemeActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView

internal class DialogListActivity(
  override val presenter: ChatPresenter,
  private val openDrawer: () -> Unit,
  private val menuChanged: () -> Unit,
  private val choose: (MediaChoice) -> Unit,
  private val updateProfile: (UserProfile?) -> Unit,
  private val updateRequests: (Int) -> Unit
) :
  BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.DIALOGS
  override val titleRes = R.string.app_brand

  private val chatViews = ChatViewCache()
  private lateinit var menu: FloatingMenu
  private var entering = 0
  private lateinit var list: RecyclerListView
  private var latest: ChatState? = null
  private var lastError = 0
  private val dialogs = DialogListAdapter(presenter::previewProfile) { row ->
    if (null == row.groupName) {
      presenter.friendChat(row.peerId)?.let(::openChat)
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
    if (presenter.signedIn) {
      presenter.groups.creation.reset()
      presentActivity(groupCreate())
    }
  }

  fun scanner() = ScanActivity(presenter) { code ->
    when (code.kind) {
      RippleCode.Kind.USER  -> presentActivity(ContactsActivity(presenter, choose, initialId = code.id))
      RippleCode.Kind.GROUP -> {
        val room = presenter.groups.threads[code.id]
        if (null != room) {
          openGroup(room)
        } else if (presenter.groups.creation.busy) {
          Toast.makeText(context, R.string.qr_busy, Toast.LENGTH_SHORT).show()
        } else {
          presenter.groups.creation.run {
            reset()
            joining = true
            number = code.id.toString()
          }
          presentActivity(groupCreate())
        }
      }
    }
  }

  fun groupCreate() = GroupCreateActivity(presenter) { id ->
    entering = id
    latest?.let(::filter)
  }

  fun openChat(target: ChatTarget) {
    if (presenter.signedIn) {
      presenter.selectedGroup = target as? ChatTarget.Group
      presentActivity(ChatActivity(presenter, target, choose, chatViews))
    }
  }

  fun openProfile() {
    if (presenter.signedIn && 0 < presenter.userId) {
      presentActivity(ProfileActivity(presenter.userId, presenter))
    }
  }

  fun openContacts(strangers: Boolean = false) {
    if (presenter.signedIn) {
      presentActivity(ContactsActivity(presenter, choose, strangers))
    }
  }

  fun openSettings() = presentActivity(SettingsActivity(presenter.cache))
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
    menu = FloatingMenu(body, list, menuChanged, { openContacts() }, ::startGroup) { presentActivity(scanner()) }
    body.setBackgroundColor(colors.surface)
    return body
  }

  override fun onStart() {
    presenter.selectedGroup = null
    presenter.selectDirect(0)
    presenter.groups.select(0)
    presenter.attach(this)
  }

  override fun onStop() {
    chatViews.stop()
    entering = 0
    menu.reset()
    presenter.detach(this)
  }

  override fun onDestroy() {
    chatViews.stop()
    list.adapter = null
  }

  override fun render(state: ChatState) {
    latest = state
    updateProfile(state.profiles.entries[state.userId])
    val requests = presenter.contacts.unseen
    actionbar.requests = requests
    updateRequests(requests)
    val offline = !state.online && !state.connecting
    val title = context.getString(when {
      state.connecting -> R.string.chat_connecting
      offline          -> R.string.connection_lost
      else             -> titleRes
    })
    actionbar.retryConnection = if (offline) { presenter::retry } else { null }
    if (title != actionbar.title) {
      actionbar.title = title
    }
    if (state.online && 0 != state.status && state.status != lastError) {
      Toast.makeText(context, state.status, Toast.LENGTH_SHORT).show()
    }
    lastError = state.status
    filter(state)
  }

  private fun draftPreview(room: Int): String {
    val drafts = presenter.history.drafts
    val text = drafts.text(room).replace('\n', ' ').trim()
    val mime = drafts.mime(room) ?: return text
    val label = when {
      mime.startsWith("image/") -> R.string.chat_draft_photo
      mime.startsWith("video/") -> R.string.chat_draft_video
      else                      -> R.string.chat_draft_audio
    }
    val attachment = context.getString(label)
    return if (text.isEmpty()) { attachment } else { context.getString(R.string.chat_draft_mixed, attachment, text) }
  }

  private fun filter(state: ChatState) {
    val query = actionbar.searchText.trim()
    val items = mutableListOf<DialogSummary>()
    for (friend in presenter.contacts.contacts) {
      if (friend.pending || (!friend.nickname.contains(query, ignoreCase = true) && !friend.id.toString().contains(query))) {
        continue
      }
      val dialog = presenter.direct.dialogs[friend.id]
      val draft = draftPreview(friend.id)
      if (null != dialog || draft.isNotBlank()) {
        items.add(DialogSummary(
          state.userId, friend.id, dialog?.last, draft, dialog?.unread ?: 0, state.profiles.entries[friend.id],
          contact = friend, photoDraft = "image/jpeg" == presenter.history.drafts.mime(friend.id)
        ))
      }
    }
    for (group in presenter.groups.threads.values) {
      if (group.name.contains(query, ignoreCase = true) || group.id.toString().contains(query)) {
        items.add(DialogSummary(state.userId, group.id, group.recent ?: group.messages.lastOrNull(), draftPreview(-group.id), 0, null, group.name, groupPhoto = group.photo))
      }
    }
    items.sortByDescending { it.last?.time ?: 0 }
    searchChanged()
    list.let {
      val ready = if (state.online) {
        presenter.contacts.loaded && presenter.direct.loaded && presenter.groups.listReady
      } else {
        state.homeReady && !state.connecting
      }
      it.isEmptyViewEnabled = ready && items.isEmpty()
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
    if (items.isNotEmpty()) {
      chatViews.start(list)
    }
    dialogs.submitList(items) {
      val room = presenter.groups.threads[entering] ?: return@submitList
      entering = 0
      openGroup(room)
    }
  }
}
