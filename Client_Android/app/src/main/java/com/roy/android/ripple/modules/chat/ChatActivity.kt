package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.doOnNextLayout
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.core.RippleClient.ChatAction
import com.roy.android.ripple.modules.chat.composer.ChatComposer
import com.roy.android.ripple.modules.chat.message.ChatItemAnimator
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.ChatMessageAdapter
import com.roy.android.ripple.modules.chat.message.ChatViewport
import com.roy.android.ripple.modules.chat.message.MessageMenu
import com.roy.android.ripple.modules.chat.message.SenderAnchor
import com.roy.android.ripple.modules.chat.message.VisibleMessages
import com.roy.android.ripple.modules.chat.message.arrivalStart
import com.roy.android.ripple.modules.chat.message.atMessagePageEnd
import com.roy.android.ripple.modules.chat.message.message
import com.roy.android.ripple.modules.group.GroupDetailActivity
import com.roy.android.ripple.modules.media.ChatMediaHost
import com.roy.android.ripple.modules.media.ChatMediaPreview
import com.roy.android.ripple.modules.media.ChatPlayback
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.ProfileOrigin
import com.roy.android.ripple.modules.storage.ReadingPosition
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class ChatActivity(
  override val presenter: ChatPresenter,
  private val target: ChatTarget
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  var preloadedViews: ChatViewCache? = null
  var startAt: Long? = null
  override val route = target.route
  override val titleRes = R.string.chat_dialogs

  private lateinit var notice: ChatNotice
  private lateinit var messages: ChatMessageAdapter
  private lateinit var visible: VisibleMessages
  private lateinit var list: RecyclerListView
  private lateinit var layout: LinearLayoutManager
  private lateinit var latest: AppCompatImageButton
  private lateinit var composer: ChatComposer
  private lateinit var playback: ChatPlayback
  private var preview: ChatMediaPreview? = null
  private var callPicker: AlertDialog? = null
  private val previewing get() = preview?.root?.isVisible ?: false

  private fun mediaPreview() = preview ?: ChatMediaPreview(context).also { viewer ->
    viewer.thumbnail = { id -> messages.thumbnail(list, id) }
    var restore: (() -> Unit)? = null
    viewer.onVisibility = { visible ->
      if (visible) {
        restore = (context.themeHost() as ChatMediaHost).presentMedia(viewer.root)
      } else {
        restore?.invoke()
        restore = null
      }
    }
    preview = viewer
  }

  private val scope = MainScope()
  private var menu: Job? = null
  private var selected: Long? = null
  private var started = false
  private var leaving = false
  private var unread = 0
  private var nickname = target.name
  private var online = false
  private val animator = ChatItemAnimator()
  private var emptyConversation = false
  private var displayed = emptyList<ChatMessage>()
  private var senderAnchor: SenderAnchor? = null
  val profileOrigin get() = if (null == groupId) { ProfileOrigin.CHAT } else { ProfileOrigin.GROUP }
  private val groupId = target.groupId
  private val friendId = target.friendId
  private var earlier: MaterialButton? = null
  private val key = target.key
  private val viewport = ChatViewport()
  private var submittedWithNewer: Boolean? = null
  private var awaitingLayout = false
  private var scrollGeneration = 0L
  private val newer get() = if (null != groupId) { presenter.groups.threads[groupId]?.newer ?: false } else { presenter.direct.newer }

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) {
      if (!consumeBack()) {
        finish()
      }
    }
    actionbar.let {
      it.title = target.name
      it.subtitle = context.getString(if (null != friendId && 1 < friendId) {
        R.string.chat_e2ee
      } else {
        R.string.chat_no_e2ee
      })
      if (null != friendId && 1 < friendId) {
        it.action(R.id.chat_call, R.drawable.ic_call_phone, context.getString(R.string.call_choose)) { chooseCall(friendId) }
      }
      val photo = if (target is ChatTarget.Private) { presenter.profile(target.id)?.photo } else { presenter.groups.threads[target.id]?.photo }
      it.avatar = ActionbarState.Avatar(target.key, nickname, ::openDetails, photo)
    }
  }

  private fun chooseCall(peer: Int) {
    if (!started || null != callPicker || presenter.calls.active) {
      return
    }
    val kinds = arrayOf(context.getString(R.string.call_voice), context.getString(R.string.call_video))
    callPicker = rippleDialog(context)
      .setTitle(R.string.call_choose)
      .setItems(kinds) { _, index -> presenter.calls.dial(peer, video = 1 == index) }
      .setNegativeButton(android.R.string.cancel, null)
      .setOnDismissListener { callPicker = null }
      .show()
  }

  fun prepareCall(): Boolean {
    if (!started || composer.recording) {
      return false
    }
    callPicker?.dismiss()
    playback.stop()
    preview?.hide()
    composer.hideKeyboard()
    return true
  }

  private fun openSender(anchor: SenderAnchor, avatar: AvatarView) {
    if (!started || leaving || null == groupId || previewing || composer.recording || !presenter.signedIn) {
      return
    }
    list.stopScroll()
    val profile = ProfileActivity(anchor.user, presenter, ProfileOrigin.GROUP)
    profile.actionbar.avatarOrigin = avatar.origin(anchor.user)
    senderAnchor = anchor.takeIf { null != profile.actionbar.avatarOrigin }
    presentActivity(profile)
  }

  private fun openDetails() {
    senderAnchor = null
    val details = when (target) {
      is ChatTarget.Private -> ProfileActivity(target.id, presenter, ProfileOrigin.CHAT)
      is ChatTarget.Group   -> groupDetails(target.id) ?: return
    }
    presentActivity(details)
  }

  fun groupDetails(id: Int): GroupDetailActivity? {
    val group = target as? ChatTarget.Group ?: return null
    if (id != group.id) {
      return null
    }
    return GroupDetailActivity(group, presenter).apply {
      this.onExit = ::groupExited
    }
  }

  private fun groupExited(id: Int) {
    if (target is ChatTarget.Group && target.id == id) {
      presenter.selectedGroup = null
      finish()
    }
  }

  override fun createBody(): View {
    val cache = preloadedViews ?: ChatViewCache()
    notice = ChatNotice(context, presenter::retry, cache)
    playback = ChatPlayback(context)
    messages = ChatMessageAdapter(context, presenter, playback, target, cache).apply {
      this.onSender = ::openSender
      this.onPreview = ::showMedia
      this.onRecover = { presenter.securityDetail("")?.let(::presentActivity) }
      this.onMenu = ::showMenu
    }
    val history = historyView()
    if (null != groupId) {
      actionbar.findReturnAvatar = { user ->
        senderAnchor?.takeIf { it.user == user }?.let { messages.senderAvatar(list, it) }
      }
    }
    composer = ChatComposer(context, presenter, playback, target, cache).apply {
      this.onScrollToLatest = ::scrollToLatest
      this.onPreviewDraft = { draft, source ->
        playback.stop()
        messages.finishSelection()
        mediaPreview().openDraft(draft, source)
      }
    }
    visible = VisibleMessages(list, { sender -> sender != presenter.userId && (null != groupId || sender == friendId) }, ::uncovered) { ids ->
      if (null != friendId) {
        presenter.direct.visible(friendId, ids)
      } else if (null != groupId) {
        presenter.groups.visible(groupId, ids)
      }
    }
    val chat = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      if (null != groupId || null != friendId) {
        val load = cache.button(context).apply {
          this.setText(R.string.group_earlier)
          this.setTextColor(context.palette().actionText)
          this.setOnClickListener {
            browseHistory()
            if (null != groupId) {
              presenter.groups.earlier(groupId)
            } else {
              presenter.direct.earlier()
            }
          }
          this.isVisible = false
        }
        earlier = load
        this.addView(load, MATCH_PARENT, WRAP_CONTENT)
      }
      this.addView(history, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(composer.root, MATCH_PARENT, WRAP_CONTENT)
    }
    return FrameLayout(context).apply {
      this.addView(chat, MATCH_PARENT, MATCH_PARENT)
      this.addView(composer.layers, MATCH_PARENT, MATCH_PARENT)
      actionbar.chatBody = this
    }
  }

  private fun uncovered() = null == viewport.restoring && !awaitingLayout && started && !leaving && 0 < unread && null == selected && 1f <= (actionbar.chatBody?.alpha ?: 0f) &&
    !previewing && !composer.covered

  fun backGesture(active: Boolean) {
    if (started && leaving != active) {
      leaving = active
      visible.reset()
    }
  }

  private fun showMenu(anchor: View, row: ChatMessage, deleteOnly: Boolean) {
    if (!started || null != selected || null == displayed.message(row.id)) {
      return
    }
    selected = row.id
    menu = scope.launch {
      try {
        val action = MessageMenu(context).choose(anchor, row, presenter.userId == row.sender, nickname, deleteOnly)
        if (MessageMenu.DELETE == action || MessageMenu.FOR_EVERYONE == action) {
          if (null != friendId) {
            presenter.direct.delete(friendId, row.id, MessageMenu.FOR_EVERYONE == action)
          }
        }
      } finally {
        selected = null
        list.invalidate()
      }
    }
  }

  private fun circleButton(icon: Int, label: Int, fill: Int, ink: Int) = AppCompatImageButton(context).apply {
    this.setImageResource(icon)
    this.setColorFilter(ink)
    this.contentDescription = context.getString(label)
    val shape = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(fill)
    }
    val ripple = ColorStateList.valueOf(MaterialColors.compositeARGBWithAlpha(ink, 48))
    this.background = RippleDrawable(ripple, shape, null)
    this.setPadding(0, 0, 0, 0)
  }

  private fun historyView(): View {
    val colors = context.palette()
    latest = circleButton(R.drawable.ic_chat_latest, R.string.chat_latest, colors.secondaryContainer, colors.onSecondaryContainer).apply {
      this.isVisible = false
      this.elevation = 3.dpf
      this.setOnClickListener { scrollToLatest() }
    }
    layout = object : LinearLayoutManager(context, RecyclerView.VERTICAL, true) {
      // The composer and parent own the viewport. A provisional measure must not reposition rows.
      override fun isAutoMeasureEnabled() = false
    }
    list = RecyclerListView(context).apply {
      this.isEmptyViewEnabled = false
      this.layoutManager = this@ChatActivity.layout
      this.setHasFixedSize(true)
      this.adapter = messages
      this.itemAnimator = animator
      this.clipToPadding = false
      this.setPadding(0, 8.dpi, 0, 8.dpi)
      this.setOnGenericMotionListener { _, event ->
        if (MotionEvent.ACTION_SCROLL == event.actionMasked) {
          browseHistory()
        }
        false
      }
      this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
        override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
          val end = atPageEnd()
          latest.isVisible = newer || !end
          if (0 < dy && newer && !viewport.following && !awaitingLayout && end) {
            if (null != groupId) {
              presenter.groups.moreRecent(groupId, false)
            } else {
              presenter.direct.moreRecent()
            }
          }
        }

        override fun onScrollStateChanged(recyclerView: RecyclerView, newState: Int) {
          if (RecyclerView.SCROLL_STATE_DRAGGING == newState || RecyclerView.SCROLL_STATE_SETTLING == newState) {
            browseHistory()
          }
          if (RecyclerView.SCROLL_STATE_IDLE == newState) {
            remember()
          }
        }
      })
    }
    return FrameLayout(context).apply {
      this.setBackgroundColor(colors.chatBackground)
      this.addView(list, MATCH_PARENT, MATCH_PARENT)
      this.addView(latest, FrameLayout.LayoutParams(48.dpi, 48.dpi, Gravity.BOTTOM or Gravity.END).apply {
        this.marginEnd = 12.dpi
        this.bottomMargin = 12.dpi
      })
    }
  }

  fun dismissPreview(): Boolean {
    if (!previewing) {
      return false
    }
    preview?.dismiss()
    return true
  }

  fun consumeBack() = dismissPreview() || messages.finishSelection() || composer.consumeBack()

  private fun showMedia(row: ChatMessage) {
    if (!started || previewing || null == displayed.message(row.id)) {
      return
    }
    list.stopScroll()
    messages.finishSelection()
    composer.hideKeyboard()
    playback.stop()
    mediaPreview().open(row) { presenter.download(it) }
  }

  private fun browseHistory() {
    ++scrollGeneration
    awaitingLayout = false
    viewport.browse()
  }

  private fun atPageEnd(): Boolean {
    if (0 == messages.itemCount) {
      return true
    }
    val newest = layout.findViewByPosition(0) ?: return false
    return atMessagePageEnd(list.getChildAdapterPosition(newest), list.height - list.paddingBottom, layout.getDecoratedBottom(newest))
  }

  private fun savePosition(position: ReadingPosition?) {
    presenter.history.remember(key, position)
    if (null != friendId && presenter.direct.peer == friendId) {
      presenter.direct.anchor = position?.message ?: 0L
    }
  }

  private fun remember() {
    if (!started || !presenter.signedIn || null != viewport.restoring || viewport.following ||
      awaitingLayout || 0 == list.childCount) {
      return
    }
    // A pending receipt can change adapter positions, but it cannot undo a visible scroll to the end.
    val position = layout.findFirstVisibleItemPosition()
    if (RecyclerView.NO_POSITION == position) {
      return
    }
    if (0 == position && !newer && atPageEnd()) {
      viewport.open(null)
      savePosition(null)
      return
    }
    if (list.hasPendingAdapterUpdates()) {
      return
    }
    val holder = list.findViewHolderForAdapterPosition(position) as? ChatMessageAdapter.Holder ?: return
    val row = holder.row ?: return
    if (0L < row.id && position == holder.bindingAdapterPosition) {
      val offset = list.height - list.paddingBottom - layout.getDecoratedBottom(holder.itemView)
      savePosition(ReadingPosition(row.id, offset))
    }
  }

  private fun scrollToLatest() {
    // stopScroll may dispatch idle synchronously, before the next layout consumes the request.
    ++scrollGeneration
    awaitingLayout = false
    viewport.open(null)
    savePosition(null)
    list.stopScroll()
    if (newer) {
      if (null != groupId) {
        presenter.groups.moreRecent(groupId, true)
      } else {
        presenter.direct.latest()
      }
    } else if (0 < messages.itemCount) {
      layout.scrollToPositionWithOffset(0, 0)
    }
  }

  override fun onStart() {
    started = true
    submittedWithNewer = null
    viewport.open(startAt?.let { ReadingPosition(it, 8.dpi) } ?: presenter.history[key])
    composer.start()
    presenter.selectRoom(key, viewport.restoring?.message ?: 0L, null != startAt)
    startAt = null
    if (null != friendId && null == presenter.profile(friendId)) {
      presenter.refreshProfile(friendId)
    }
    presenter.attach(this)
    messages.resume(list)
    visible.start()
  }

  override fun onStop() {
    remember()
    started = false
    actionbar.activitySubtitle = null
    browseHistory()
    leaving = false
    visible.stop()
    callPicker?.dismiss()
    callPicker = null
    menu?.cancel()
    menu = null
    selected = null
    presenter.detach(this)
    notice.finishAnimation()
    preview?.hide()
    composer.stop()
    presenter.history.drafts.dialogs.flush(key)
    playback.stop()
    messages.pause(list)
  }

  override fun onDestroy() {
    actionbar.chatBody = null
    actionbar.findReturnAvatar = null
    senderAnchor = null
    scope.cancel()
    composer.close()
    list.adapter = null
    messages.close()
    playback.close()
    preview?.close()
  }

  override fun chatAction(peer: Int, kind: Int) {
    if (!started || peer != friendId) {
      return
    }
    actionbar.activitySubtitle = when (kind) {
      ChatAction.TYPING   -> context.getString(R.string.chat_action_typing)
      ChatAction.AUDIO    -> context.getString(R.string.chat_action_audio)
      ChatAction.VIDEO    -> context.getString(R.string.chat_action_video)
      ChatAction.THINKING -> context.getString(R.string.chat_action_thinking)
      else                -> null
    }
  }

  override fun render(state: ChatState) {
    if (!online && state.online) {
      messages.retryVisibleMedia(list)
    }
    online = state.online
    if (null != friendId) {
      val direct = presenter.direct
      val contact = presenter.contacts.friend(friendId)
      if (null == contact || !state.online) {
        actionbar.activitySubtitle = null
      }
      val photo = presenter.profile(friendId)?.photo
      if (null != contact && (nickname != contact.nickname || actionbar.avatar?.photo !== photo)) {
        nickname = contact.nickname
        actionbar.let {
          it.avatar = ActionbarState.Avatar(friendId, nickname, ::openDetails, photo)
          it.title = nickname
        }
      }
      val status = when {
        !state.online || 0 != state.status -> state.status
        null == contact                    -> R.string.private_failed
        else                               -> direct.status
      }
      earlier?.let {
        it.isVisible = direct.canLoad
        it.isEnabled = state.online && null != contact
      }
      unread = direct.dialogs[friendId]?.unread ?: 0
      val conversation = ChatState(
        state.userId, messages = presenter.outbox.rows(friendId, direct.messages), online = state.online && null != contact,
        sending = state.sending || direct.sending, unread = unread, status = status,
        preparing = state.preparing, attachment = state.attachment
      )
      notice.render(conversation)
      composer.render(conversation)
      showMessages(conversation)
      return
    }
    if (null != groupId) {
      val groups = presenter.groups
      val thread = groups.threads[groupId]
      unread = thread?.unread ?: 0
      if (null != thread && (nickname != thread.name || actionbar.avatar?.photo !== thread.photo)) {
        nickname = thread.name
        actionbar.let {
          it.avatar = ActionbarState.Avatar(-groupId, nickname, ::openDetails, thread.photo)
          it.title = nickname
        }
      }
      val status = when {
        !state.online || 0 != state.status -> state.status
        null == thread                     -> R.string.group_no_access
        else                               -> groups.status(groupId)
      }
      earlier?.let {
        it.isVisible = thread?.earlier?.isNotEmpty() ?: false
        it.isEnabled = state.online && !groups.loading(groupId)
      }
      val group = ChatState(
        state.userId, messages = presenter.outbox.rows(-groupId, thread?.messages.orEmpty()), online = state.online && null != thread,
        sending = state.sending || groups.sending(groupId), status = status,
        preparing = state.preparing, attachment = state.attachment
      )
      notice.render(group)
      messages.members(thread?.members.orEmpty(), thread?.memberProfiles.orEmpty(), state.profiles.entries)
      composer.render(group)
      val anchor = viewport.restoring?.message
      if (!groups.loading(groupId) || (null == anchor && !newer) || (null != anchor && null != group.messages.message(anchor))) {
        showMessages(group)
      }
      return
    }
  }

  private fun showMessages(state: ChatState) {
    val empty = state.online && state.messages.isEmpty() && if (null != friendId) {
      null == presenter.direct.dialogs[friendId]?.last
    } else {
      null == presenter.groups.threads[groupId]?.recent
    }
    if (empty) {
      list.emptyState = RecyclerListView.EmptyState(
        R.drawable.ic_chat_emoji, context.getString(R.string.chat_empty, nickname), context.getText(R.string.list_chat_hint)
      )
    }
    val wasEmpty = emptyConversation
    emptyConversation = empty
    list.isEmptyViewEnabled = empty
    latest.isVisible = newer || !atPageEnd()
    if (submittedWithNewer == newer && displayed == state.messages) {
      return
    }
    if (selected?.let { null == state.messages.message(it) } ?: false) {
      menu?.cancel()
    }
    val rows = state.messages
    preview?.updateMessages(rows)
    val previous = messages.chronological
    val arrival = arrivalStart(previous, rows, wasEmpty)
    val atBottom = !newer && atPageEnd()
    if (viewport.submit(displayed, rows)) {
      savePosition(null)
      list.stopScroll()
    }
    displayed = rows
    submittedWithNewer = newer
    messages.userId = state.userId
    val generation = scrollGeneration
    messages.show(list, rows) {
      if (!started || rows !== displayed || generation != scrollGeneration) {
        return@show
      }
      val target = viewport.anchor(rows, newer) ?: return@show
      if (viewport.following && !atBottom) {
        animator.jumpToEnd(list)
      } else if (viewport.following && null != arrival && !previewing) {
        animator.arriving(list, rows.size - arrival)
      }
      // The layout manager resolves the bottom edge during layout, including rows taller than the screen.
      awaitingLayout = true
      layout.scrollToPositionWithOffset(target.position, target.offset)
      list.doOnNextLayout {
        if (!started || generation != scrollGeneration || rows !== displayed) {
          return@doOnNextLayout
        }
        awaitingLayout = false
        viewport.laidOut(presenter.outbox.canRetry(key, rows.last()))
        latest.isVisible = newer || !atPageEnd()
      }
    }
  }
}
