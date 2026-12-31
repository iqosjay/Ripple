package com.roy.android.ripple.modules.main

import android.content.DialogInterface
import android.os.Parcelable
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.recyclerview.widget.DefaultItemAnimator
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.checkbox.MaterialCheckBox
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.DialogReply
import com.roy.android.ripple.modules.about.AboutActivity
import com.roy.android.ripple.modules.about.LicensesActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.chat.ChatViewCache
import com.roy.android.ripple.modules.chat.connecting
import com.roy.android.ripple.modules.chat.friendChat
import com.roy.android.ripple.modules.contacts.ContactsActivity
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.group.GroupCreateActivity
import com.roy.android.ripple.modules.group.GroupThread
import com.roy.android.ripple.modules.notifications.NoticeTab
import com.roy.android.ripple.modules.notifications.NotificationCenterActivity
import com.roy.android.ripple.modules.notifications.historyOffer
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.ProfileOrigin
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.scan.RippleCode
import com.roy.android.ripple.modules.scan.ScanActivity
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.ThemeActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView

internal class DialogListActivity(
  override val presenter: ChatPresenter,
  private val menuHost: FrameLayout,
  private val archived: Boolean
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  var onOpenDrawer: (() -> Unit)? = null
  var onMenuChanged: (() -> Unit)? = null
  var onProfileChanged: ((UserProfile?) -> Unit)? = null
  var onRequestsChanged: ((Int) -> Unit)? = null

  override val route = if (archived) { RippleRoutes.ARCHIVED } else { RippleRoutes.DIALOGS }
  override val titleRes = if (archived) { R.string.dialogs_archived } else { R.string.app_brand }

  private val chatViews = ChatViewCache()
  private var menu: FloatingMenu? = null
  private var offer: View? = null
  private var entering = 0
  private lateinit var list: RecyclerListView
  private var pendingPosition: Parcelable? = null

  fun savePosition(): Parcelable? = pendingPosition ?: list.layoutManager?.onSaveInstanceState()

  fun restorePosition(position: Parcelable) {
    pendingPosition = position
  }

  private var latest: ChatState? = null
  private var lastError = 0
  private val settings get() = presenter.history.drafts.dialogs
  private val selected = linkedSetOf<Int>()
  private lateinit var gestures: DialogGestures
  private var showArchive = false
  private var started = false
  private var activeRoom = 0
  private lateinit var searchProgress: LinearProgressIndicator
  private val search = HistorySearch(presenter.history) { latest?.let(::filter) }

  fun accompany(room: Int) {
    if (room == activeRoom) {
      return
    }
    activeRoom = room
    started = 0 != room
    if (!started) {
      search.stop()
      gestures.reset()
      chatViews.stop()
      menu?.reset()
    }
    presenter.observeList(this, started)
  }
  val allowsDrawer get() = !archived && selected.isEmpty()
  private val dialogs = DialogListAdapter(contacts = false).apply {
    this.onPreviewProfile = presenter::previewProfile
    this.onSelect = ::select
    this.onOpen = { row, _ -> openDialog(row) }
  }

  private fun openDialog(row: DialogSummary) {
    if (null != row.query) {
      val hit = row.last ?: return
      if (row.query != actionbar.searchText.trim() || !settings[row.key].visible(hit.id)) {
        return
      }
      val target = if (null == row.groupName) {
        presenter.friendChat(row.peerId)
      } else {
        presenter.groups.threads[row.peerId]?.let { ChatTarget.Group(it.id, it.name, presenter.groups) }
      }
      if (null != target) {
        showChat(target, hit.id)
      }
      return
    }
    if (0 != activeRoom && row.key == activeRoom && selected.isEmpty()) {
      return
    }
    if (0 == row.key) {
      archivePage()?.let(::presentActivity)
    } else if (selected.isNotEmpty()) {
      select(row)
    } else if (null == row.groupName) {
      presenter.friendChat(row.peerId)?.let(::openChat)
    } else {
      presenter.groups.threads[row.peerId]?.let(::openGroup)
    }
  }

  val menuExpanded get() = menu?.showing ?: false
  fun collapseMenu() = menu?.collapse() ?: false

  fun searchChanged() {
    menu?.setAvailable(allowsDrawer && !actionbar.searchOpen)
  }

  fun archivePage() = if (archived) {
    null
  } else {
    DialogListActivity(presenter, menuHost, archived = true).apply {
      this.onMenuChanged = this@DialogListActivity.onMenuChanged
      this.onProfileChanged = this@DialogListActivity.onProfileChanged
      this.onRequestsChanged = this@DialogListActivity.onRequestsChanged
    }
  }

  private fun revealArchive(visible: Boolean) {
    showArchive = visible
    latest?.let(::filter)
  }

  private fun move(keys: List<Int>) {
    showArchive = false
    keys.forEach { settings.set(it, DialogReply.ARCHIVED, !archived) }
    clearSelection()
    latest?.let(::filter)
  }

  fun clearSelection(): Boolean {
    if (selected.isEmpty()) {
      return false
    }
    selected.clear()
    updateSelection()
    return true
  }

  private fun select(row: DialogSummary) {
    if (actionbar.searchOpen || !started || 0 == row.key) {
      return
    }
    if (!selected.add(row.key)) {
      selected.remove(row.key)
    }
    updateSelection()
  }

  private fun updateSelection() {
    if (selected.isEmpty()) {
      configureActionbar()
      latest?.let(::render)
    } else {
      val keys = selected.toList()
      val pin = !keys.all { settings[it].pinned }
      val mute = !dialogs.currentList.filter { it.key in keys }.all { it.muted }
      fun action(icon: Int, title: Int, click: () -> Unit) = ActionbarState.Action(
        View.NO_ID, icon, context.getString(title), click = { if (started && keys == selected.toList()) { click() } }
      )
      actionbar.run {
        retryConnection = null
        navigation(MenuDrawable.Icon.CLOSE, context.getString(R.string.dialogs_close)) { clearSelection() }
        title = context.getString(R.string.dialogs_selected, keys.size)
        selectionActions = listOf(
          action(if (pin) { R.drawable.ic_dialog_pin } else { R.drawable.ic_dialog_unpin },
            if (pin) { R.string.dialogs_pin } else { R.string.dialogs_unpin }) {
            keys.forEach { settings.set(it, DialogReply.PINNED, pin) }
            clearSelection()
          },
          action(if (mute) { R.drawable.ic_dialog_mute } else { R.drawable.ic_dialog_unmute },
            if (mute) { R.string.dialogs_mute } else { R.string.dialogs_unmute }) {
            keys.forEach { settings.set(it, DialogReply.MUTED, mute) }
            clearSelection()
          },
          action(if (archived) { R.drawable.ic_dialog_unarchive } else { R.drawable.ic_dialog_archive },
            if (archived) { R.string.dialogs_unarchive } else { R.string.dialogs_archive }) { move(keys) }
        )
        action(R.id.bar_action, R.drawable.ic_profile_remove, context.getString(R.string.dialogs_delete)) { confirmDelete(keys) }
      }
      latest?.let(::filter)
    }
    onMenuChanged?.invoke()
  }

  private fun confirmDelete(keys: List<Int>) {
    // Keep the confirmation boundary fixed even if a new message arrives while the dialog is open.
    val rows = dialogs.currentList.filter { it.key in keys }
    if (rows.isEmpty() || keys.size != rows.size) {
      return
    }
    val message = context.getString(R.string.dialogs_remove, rows.size)
    val builder = rippleDialog(context)
    val both = if (rows.all { 0 < it.key && 0L < (it.last?.id ?: 0L) }) {
      MaterialCheckBox(builder.context).apply {
        this.setText(R.string.dialogs_also_delete)
        this.isChecked = false
        this.isSaveEnabled = false
        this.minHeight = 48.dpi
      }
    } else {
      null
    }
    if (null != both) {
      builder.setView(FrameLayout(context).apply {
        this.setPaddingRelative(20.dpi, 0, 20.dpi, 0)
        this.addView(both, MATCH_PARENT, WRAP_CONTENT)
      })
    }
    val dialog = builder.setTitle(R.string.dialogs_delete)
      .setMessage(message)
      .setNegativeButton(android.R.string.cancel, null)
      .setPositiveButton(R.string.dialogs_delete) { _, _ ->
        if (started && keys == selected.toList()) {
          clearSelection()
          for (row in rows) {
            val last = row.last?.id ?: 0L
            if (null != both && both.isChecked) {
              presenter.clearPrivateHistory(row.key, last)
            } else {
              presenter.dismissDialog(row.key, last)
            }
          }
          latest?.let(::filter)
        }
      }.show()
    both?.setOnCheckedChangeListener { _, checked ->
      dialog.setMessage(if (checked) { context.getText(R.string.dialogs_clear_warning) } else { message })
      dialog.getButton(DialogInterface.BUTTON_POSITIVE).setText(if (checked) { R.string.dialogs_clear_both } else { R.string.dialogs_delete })
    }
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

  fun scanner() = ScanActivity(presenter).apply {
    this.onScan = ::openCode
  }

  private fun openCode(code: RippleCode) {
    when (code.kind) {
      RippleCode.Kind.USER, RippleCode.Kind.EMAIL -> presentActivity(ContactsActivity(presenter).apply {
        this.initialQuery = code.email ?: code.id.toString()
      })
      RippleCode.Kind.GROUP                       -> {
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

  fun groupCreate() = GroupCreateActivity(presenter).apply {
    this.onEntered = { id ->
      entering = id
      latest?.let(::filter)
    }
  }

  fun openChat(target: ChatTarget) = showChat(target, null)

  private fun showChat(target: ChatTarget, message: Long?) {
    if (presenter.signedIn) {
      presenter.selectedGroup = target as? ChatTarget.Group
      presentActivity(ChatActivity(presenter, target).apply {
        this.preloadedViews = chatViews
        this.startAt = message
      })
    }
  }

  fun openProfile() {
    if (presenter.signedIn && 0 < presenter.userId) {
      presentActivity(ProfileActivity(presenter.userId, presenter, ProfileOrigin.DRAWER))
    }
  }

  fun openContacts() {
    if (presenter.signedIn) {
      presentActivity(ContactsActivity(presenter))
    }
  }

  fun openNotifications(securityId: String? = null) {
    if (!presenter.signedIn) {
      return
    }
    val center = presenter.notifications
    center.selectedTab = NoticeTab.ALL
    if (!securityId.isNullOrEmpty()) {
      center.viewed(center.entries(presenter).filter { it.security?.id == securityId }, NoticeTab.SECURITY)
    }
    val detail = securityId?.let { presenter.securityDetail(it) }
    presentActivity(detail ?: NotificationCenterActivity(presenter))
  }

  fun openArchive() {
    archivePage()?.let(::presentActivity)
  }

  fun returnHome() {
    if (archived) {
      finish()
    } else {
      list.smoothScrollToPosition(0)
    }
  }

  fun openSettings() = presentActivity(SettingsActivity().apply {
    this.chat = this@DialogListActivity.presenter
    this.cache = this.chat?.cache
  })
  fun openAbout() = presentActivity(AboutActivity())
  fun openLicenses() = presentActivity(LicensesActivity())
  fun openTheme() = presentActivity(ThemeActivity())
  fun openDebug(activity: DebugActivity) = presentActivity(activity)

  override fun configureActionbar() {
    actionbar.let { bar ->
      bar.selectionActions = emptyList()
      if (archived) {
        bar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) { finish() }
      } else {
        bar.navigation(MenuDrawable.Icon.MENU, context.getString(R.string.bar_open_drawer)) {
          menu?.reset()
          onOpenDrawer?.invoke()
        }
      }
      bar.searchBackDescription = context.getString(R.string.back)
      bar.enableSearch(
        R.id.bar_action,
        context.getString(R.string.bar_search_hint),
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
      this.setPadding(0, 0, 0, 16.dpi)
      this.layoutManager = LinearLayoutManager(context)
      this.addItemDecoration(DialogListAdapter.Divider(colors))
      this.adapter = dialogs
      this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
        override fun onScrolled(view: RecyclerView, dx: Int, dy: Int) {
          val last = (view.layoutManager as LinearLayoutManager).findLastVisibleItemPosition()
          if (0 < dy && last >= dialogs.itemCount - 8) {
            search.loadMore()
          }
        }
      })
      this.itemAnimator = DefaultItemAnimator().apply { this.supportsChangeAnimations = false }
    }
    searchProgress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.visibility = View.GONE
    }
    val body = FrameLayout(context).apply {
      this.addView(list, MATCH_PARENT, MATCH_PARENT)
      this.addView(searchProgress, MATCH_PARENT, WRAP_CONTENT)
    }
    gestures = DialogGestures(body, list, archived, { started && selected.isEmpty() && !menuExpanded && !actionbar.searchOpen },
      { dialogs.currentList.getOrNull(it) }).apply {
      this.onMove = { row -> move(listOf(row.key)) }
      if (!archived) {
        this.onReveal = ::revealArchive
        this.onButtonVisibility = { menu?.showButton(it) }
      }
    }
    if (!archived) {
      menu = FloatingMenu(menuHost, body, list).apply {
        this.onChanged = { onMenuChanged?.invoke() }
        this.onContact = { openContacts() }
        this.onGroup = ::startGroup
        this.onScan = { presentActivity(scanner()) }
      }
    }
    body.setBackgroundColor(colors.surface)
    if (archived) {
      return body
    }
    val card = historyOffer(context, { openNotifications("") }) {
      offer?.visibility = View.GONE
      presenter.dismissHistoryOffer()
    }
    offer = card
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(card)
      this.addView(body, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  override fun onStart() {
    accompany(0)
    started = true
    presenter.selectedGroup = null
    presenter.selectRoom(0)
    presenter.attach(this)
  }

  override fun onStop() {
    started = false
    search.stop()
    gestures.reset()
    chatViews.stop()
    entering = 0
    menu?.reset()
    presenter.detach(this)
  }

  override fun onDestroy() {
    accompany(0)
    chatViews.stop()
    search.close()
    list.adapter = null
  }

  override fun render(state: ChatState) {
    latest = state
    onProfileChanged?.invoke(state.profiles.entries[state.userId])
    val center = presenter.notifications
    val requests = center.summary(center.entries(presenter)).badge
    offer?.visibility = if (presenter.offerHistorySync) { View.VISIBLE } else { View.GONE }
    actionbar.requests = requests
    onRequestsChanged?.invoke(requests)
    val offline = !state.online && !state.connecting
    val title = context.getString(when {
      archived         -> titleRes
      state.connecting -> R.string.chat_connecting
      offline          -> R.string.connection_lost
      else             -> titleRes
    })
    actionbar.retryConnection = if (offline && allowsDrawer) { presenter::retry } else { null }
    if (selected.isEmpty() && title != actionbar.title) {
      actionbar.title = title
    }
    if (0 == activeRoom && state.online && 0 != state.status && state.status != lastError) {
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
    val previews = presenter.outbox.previews()
    for (friend in presenter.contacts.contacts) {
      if (friend.pending) {
        continue
      }
      val dialog = presenter.direct.dialogs[friend.id]
      val draft = draftPreview(friend.id)
      val last = dialog?.last
      val local = previews[friend.id]?.takeIf {
        null == last || last.clientId != it.row.clientId && last.time <= it.row.time
      }
      if (null != dialog || null != local || draft.isNotBlank()) {
        items.add(DialogSummary(
          state.userId, friend.id, last, draft, dialog?.unread ?: 0, state.profiles.entries[friend.id],
          contact = friend, photoDraft = "image/jpeg" == presenter.history.drafts.mime(friend.id),
          local = local?.row, delivery = local?.status
        ))
      }
    }
    for (group in presenter.groups.threads.values) {
      items.add(DialogSummary(state.userId, group.id, group.recent ?: group.messages.lastOrNull(), draftPreview(-group.id), group.unread, null, group.name,
        groupPhoto = group.photo, photoDraft = "image/jpeg" == presenter.history.drafts.mime(-group.id)))
    }
    val visible = items.mapNotNull { row ->
      val policy = settings[row.key]
      if (!policy.visible(row.last?.id ?: 0L) && null == row.local && row.draft.isEmpty()) {
        return@mapNotNull null
      }
      val muted = if (null != row.groupName && 0 == policy.dirty and DialogReply.MUTED) {
        presenter.groups.threads[row.peerId]?.muted ?: policy.muted
      } else {
        policy.muted
      }
      row.copy(pinned = policy.pinned, muted = muted, selected = row.key in selected, opened = 0 != activeRoom && row.key == activeRoom)
    }.sortedWith(compareByDescending<DialogSummary> { it.pinned }.thenByDescending { it.local?.time ?: it.last?.time ?: 0L })
    items.clear()
    val folder = visible.filter { settings[it.key].archived }
    if (query.isNotEmpty() && started) {
      val byRoom = (if (archived) { folder } else { visible }).associateBy { it.key }
      search.update(query, byRoom.keys.associateWith { settings[it].hiddenThrough })
      for (hit in search.results) {
        val row = byRoom[hit.room] ?: continue
        items.add(row.copy(last = hit.row, query = query, draft = "", unread = 0, pinned = false, muted = false, photoDraft = false,
          local = null, delivery = null))
      }
    } else if (archived) {
      items.addAll(folder)
    } else {
      if (folder.isEmpty() && query.isEmpty()) {
        showArchive = false
      }
      if (showArchive && folder.isNotEmpty() && query.isEmpty()) {
        val names = folder.take(5).joinToString(context.getString(R.string.dialogs_separator)) {
          it.groupName ?: it.contact?.nickname ?: it.peerId.toString()
        }
        items.add(DialogSummary(state.userId, 0, null, names, folder.sumOf { if (it.muted) { 0 } else { it.unread } }, null, context.getString(R.string.dialogs_archived)))
      }
      items.addAll(visible.filter { query.isNotBlank() || !settings[it.key].archived })
    }
    if (query.isEmpty()) {
      search.stop()
    }
    searchProgress.visibility = if (search.loading) { View.VISIBLE } else { View.GONE }
    gestures.canReveal = query.isEmpty() && !archived && !showArchive && folder.isNotEmpty()
    if (selected.retainAll(items.mapTo(hashSetOf()) { it.key })) {
      updateSelection()
      return
    }
    searchChanged()
    list.let {
      val ready = if (state.online) {
        presenter.contacts.loaded && presenter.direct.loaded && presenter.groups.listReady
      } else {
        state.homeReady && !state.connecting
      }
      it.isEmptyViewEnabled = ready && !search.loading && items.isEmpty()
      it.emptyState = if (archived && query.isBlank()) {
        RecyclerListView.EmptyState(
          R.drawable.ic_dialog_archive, context.getText(R.string.dialogs_no_archived), context.getText(R.string.dialogs_archive_hint)
        )
      } else if (query.isBlank()) {
        RecyclerListView.EmptyState(
          R.drawable.chat_camp, context.getText(R.string.chat_no_dialogs), context.getText(R.string.list_dialogs_hint), illustration = true
        )
      } else {
        RecyclerListView.EmptyState(
          R.drawable.ic_bar_search, context.getText(R.string.bar_search_empty), context.getText(R.string.list_search_hint)
        )
      }
    }
    if (0 == activeRoom && items.isNotEmpty()) {
      chatViews.start(list)
    }
    dialogs.submitList(items) {
      if (items.isNotEmpty()) {
        pendingPosition?.let {
          pendingPosition = null
          list.layoutManager?.onRestoreInstanceState(it)
        }
      }
      gestures.committed()
      val room = presenter.groups.threads[entering] ?: return@submitList
      entering = 0
      openGroup(room)
    }
  }
}
