package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewTreeObserver
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.composer.ChatComposer
import com.roy.android.ripple.modules.chat.composer.MediaChoice
import com.roy.android.ripple.modules.chat.message.ChatItemAnimator
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.ChatMessageAdapter
import com.roy.android.ripple.modules.chat.message.MessageMenu
import com.roy.android.ripple.modules.chat.message.SendFollow
import com.roy.android.ripple.modules.chat.message.VisibleMessages
import com.roy.android.ripple.modules.chat.message.arrivalStart
import com.roy.android.ripple.modules.chat.message.message
import com.roy.android.ripple.modules.group.GroupDetailActivity
import com.roy.android.ripple.modules.media.ChatMediaPreview
import com.roy.android.ripple.modules.media.ChatPlayback
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.storage.ReadingPosition
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class ChatActivity(
  override val presenter: ChatPresenter,
  private val target: ChatTarget,
  private val choose: (MediaChoice) -> Unit,
  private val cache: ChatViewCache = ChatViewCache()
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = target.route
  override val titleRes = R.string.chat_dialogs

  private lateinit var notice: ChatNotice
  private lateinit var messages: ChatMessageAdapter
  private lateinit var visible: VisibleMessages
  private lateinit var list: RecyclerListView
  private lateinit var latest: AppCompatImageButton
  private lateinit var composer: ChatComposer
  private lateinit var playback: ChatPlayback
  private lateinit var stage: FrameLayout
  private var preview: ChatMediaPreview? = null
  private var callPicker: AlertDialog? = null
  private val previewing get() = preview?.root?.isVisible ?: false

  private fun mediaPreview() = preview ?: ChatMediaPreview(context, presenter) { id -> messages.thumbnail(list, id) }.also {
    preview = it
    stage.addView(it.root, MATCH_PARENT, MATCH_PARENT)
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
  private val groupId = (target as? ChatTarget.Group)?.id
  private val friendId = (target as? ChatTarget.Private)?.id
  private var earlier: MaterialButton? = null
  private val key = groupId?.let { -it } ?: target.id
  private var restore = presenter.history[key]
  private var pendingHistory: ChatState? = null
  private val bindHistory = Runnable {
    val state = pendingHistory
    pendingHistory = null
    if (started && null != state) {
      showMessages(state)
    }
  }
  private var awaitingLayout = false
  private var jump = false
  private val sending = SendFollow()
  private val keepEnd = ViewTreeObserver.OnPreDrawListener { alignSentMessage() }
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
      if (null != friendId && 1 < friendId) {
        it.action(R.id.chat_call, R.drawable.ic_call_phone, context.getString(R.string.call_choose)) { chooseCall(friendId) }
      }
      val photo = if (target is ChatTarget.Private) { presenter.profile(target.id)?.photo } else { presenter.groups.threads[target.id]?.photo }
      it.avatar = ActionbarState.Avatar(groupId?.let { id -> -id } ?: target.id, nickname, ::openDetails, photo)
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

  private fun openDetails() {
    val details = when (target) {
      is ChatTarget.Private -> ProfileActivity(target.id, presenter, fromChat = true)
      is ChatTarget.Group   -> groupDetails(target.id) ?: return
    }
    presentActivity(details)
  }

  fun groupDetails(id: Int): GroupDetailActivity? {
    val group = target as? ChatTarget.Group ?: return null
    if (id != group.id) {
      return null
    }
    return GroupDetailActivity(group.id, group.name, group.repository, ::groupExited, presenter)
  }

  private fun groupExited(id: Int) {
    if (target is ChatTarget.Group && target.id == id) {
      presenter.selectedGroup = null
      finish()
    }
  }

  override fun createBody(): View {
    notice = ChatNotice(context, presenter::retry, cache)
    playback = ChatPlayback(context)
    messages = ChatMessageAdapter(context, presenter, playback, groupId, target.id, ::showMedia, ::showMenu, cache)
    val history = historyView()
    composer = ChatComposer(context, presenter, playback, choose, ::scrollToLatest, groupId, friendId, cache) { draft, source ->
      playback.stop()
      messages.finishSelection()
      mediaPreview().openDraft(draft, source)
    }
    visible = VisibleMessages(list, target.id, ::uncovered) {
      if (null != friendId) {
        presenter.direct.visible(friendId, it)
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
            cancelFollow()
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
    stage = FrameLayout(context).apply {
      this.addView(chat, MATCH_PARENT, MATCH_PARENT)
      this.addView(composer.layers, MATCH_PARENT, MATCH_PARENT)
      if (null == groupId) {
        actionbar.privateChatBody = this
      }
    }
    return stage
  }

  private fun uncovered() = null == restore && !awaitingLayout && started && !leaving && 0 < unread && null == selected && 1f <= (actionbar.privateChatBody?.alpha ?: 0f) &&
    !previewing && !composer.covered

  fun backGesture(active: Boolean) {
    if (null == groupId && started && leaving != active) {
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
    list = RecyclerListView(context).apply {
      this.isEmptyViewEnabled = false
      this.layoutManager = LinearLayoutManager(context).apply {
        this.stackFromEnd = true
      }
      this.adapter = messages
      this.itemAnimator = animator
      this.clipToPadding = false
      this.setPadding(0, 8.dpi, 0, 8.dpi)
      this.setOnGenericMotionListener { _, event ->
        if (MotionEvent.ACTION_SCROLL == event.actionMasked && sending.pinned) {
          cancelFollow()
        }
        false
      }
      this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
        override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
          latest.isVisible = newer || recyclerView.canScrollVertically(1)
          if (0 < dy && newer && !sending.active && !awaitingLayout && !recyclerView.canScrollVertically(1)) {
            if (null != groupId) {
              presenter.groups.moreRecent(groupId, false)
            } else {
              presenter.direct.moreRecent()
            }
          }
        }

        override fun onScrollStateChanged(recyclerView: RecyclerView, newState: Int) {
          if (RecyclerView.SCROLL_STATE_DRAGGING == newState || (sending.pinned && RecyclerView.SCROLL_STATE_SETTLING == newState)) {
            cancelFollow()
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

  fun consumeBack(): Boolean {
    if (previewing) {
      preview?.dismiss()
      return true
    }
    return messages.finishSelection() || composer.consumeBack()
  }

  private fun showMedia(row: ChatMessage) {
    if (!started || previewing || null == displayed.message(row.id)) {
      return
    }
    list.stopScroll()
    messages.finishSelection()
    composer.hideKeyboard()
    playback.stop()
    mediaPreview().open(row)
  }

  private fun cancelFollow() {
    ++scrollGeneration
    awaitingLayout = false
    sending.cancel()
    jump = false
  }

  // A history refresh, an IME resize and a receipt can all lay out different frames after the same send.
  private fun alignSentMessage(): Boolean {
    if (!sending.pinned || !started || previewing || displayed.isEmpty() || list.hasPendingAdapterUpdates() ||
      messages.currentList.lastOrNull() !== displayed.last() || list.height <= list.paddingTop + list.paddingBottom) {
      return true
    }
    if (!alignTail(messages.itemCount - 1)) {
      // Do not draw an old viewport between the diff and its corrective layout. Never stall the host.
      if (!sending.locateMissing()) {
        return true
      }
      animator.jumpToEnd(list)
      list.scrollToPosition(messages.itemCount - 1)
      return false
    }
    sending.laidOut(displayed, sending.active && presenter.outbox.canRetry(key, displayed.last()))
    return true
  }

  private fun alignTail(position: Int): Boolean {
    val layout = list.layoutManager as LinearLayoutManager
    val tail = layout.findViewByPosition(position) ?: return false
    if (position != list.getChildAdapterPosition(tail)) {
      return false
    }
    val remaining = layout.getDecoratedBottom(tail) + list.paddingBottom - list.height
    if (0 < remaining) {
      list.scrollBy(0, remaining)
    }
    return true
  }

  private fun remember() {
    if (!started || null != restore || sending.pinned || jump || awaitingLayout || !presenter.signedIn || 0 == list.childCount || displayed.isEmpty()) {
      return
    }
    val layout = list.layoutManager as LinearLayoutManager
    val index = layout.findFirstVisibleItemPosition()
    val row = messages.currentList.getOrNull(index) ?: return
    val view = layout.findViewByPosition(index) ?: return
    val saved = if (0L < row.id && (newer || list.canScrollVertically(1))) {
      ReadingPosition(row.id, layout.getDecoratedTop(view) - list.paddingTop)
    } else {
      null
    }
    presenter.history.remember(key, saved)
    if (null != friendId && presenter.direct.peer == friendId) {
      presenter.direct.anchor = saved?.message ?: 0L
    }
  }

  private fun scrollToLatest() {
    restore = null
    presenter.history.remember(key, null)
    if (newer) {
      jump = true
      if (null != groupId) {
        presenter.groups.moreRecent(groupId, true)
      } else {
        presenter.direct.latest()
      }
      return
    }
    if (null != friendId) {
      presenter.direct.anchor = 0L
    }
    if (0 < messages.itemCount) {
      list.scrollToPosition(messages.itemCount - 1)
    }
  }

  override fun onStart() {
    started = true
    list.viewTreeObserver.addOnPreDrawListener(keepEnd)
    composer.start()
    presenter.groups.select(groupId ?: 0, restore?.message ?: 0L)
    presenter.selectDirect(friendId ?: 0)
    if (null != friendId && null == presenter.profile(friendId)) {
      presenter.refreshProfile(friendId)
    }
    presenter.attach(this)
    messages.resume(list)
    if (null == groupId) {
      visible.start()
    }
  }

  override fun onStop() {
    remember()
    list.viewTreeObserver.removeOnPreDrawListener(keepEnd)
    cancelFollow()
    started = false
    pendingHistory = null
    list.removeCallbacks(bindHistory)
    leaving = false
    if (null == groupId) {
      visible.stop()
    }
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
    actionbar.privateChatBody = null
    scope.cancel()
    composer.close()
    list.adapter = null
    messages.close()
    playback.close()
    preview?.close()
  }

  override fun render(state: ChatState) {
    if (!online && state.online) {
      messages.retryVisibleMedia(list)
    }
    online = state.online
    if (null != friendId) {
      val direct = presenter.direct
      val contact = presenter.contacts.friend(friendId)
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
      if (null != thread && (nickname != thread.name || actionbar.avatar?.photo !== thread.photo)) {
        nickname = thread.name
        actionbar.let {
          it.avatar = ActionbarState.Avatar(-groupId, nickname, ::openDetails, thread.photo)
          it.title = nickname
        }
      }
      val status = when {
        !state.online  -> state.status
        null == thread -> R.string.group_no_access
        else           -> groups.status(groupId)
      }
      earlier?.let {
        it.isVisible = thread?.earlier?.isNotEmpty() ?: false
        it.isEnabled = state.online && !groups.loading(groupId)
      }
      val group = ChatState(
        state.userId, messages = presenter.outbox.rows(-groupId, thread?.messages.orEmpty()), online = state.online && null != thread,
        sending = groups.sending(groupId), status = status
      )
      notice.render(group)
      messages.members(thread?.members.orEmpty())
      composer.render(group)
      if (null == restore || !groups.loading(groupId)) {
        showMessages(group)
      }
      return
    }
  }

  private fun showMessages(state: ChatState) {
    // Coalesce the first asynchronous page while the entrance is drawing. Cached rows bind immediately.
    if (null != pendingHistory || (displayed.isEmpty() && state.messages.isNotEmpty() &&
        deferUntilTransitionEnds { list.postOnAnimation(bindHistory) })) {
      pendingHistory = state
      return
    }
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
    latest.isVisible = newer || list.canScrollVertically(1)
    if (displayed == state.messages && !jump) {
      return
    }
    if (selected?.let { null == state.messages.message(it) } ?: false) {
      menu?.cancel()
    }
    if (preview?.messageId?.let { null == state.messages.message(it) } ?: false) {
      preview?.hide()
    }
    // Restore before the next layout so the first visible frame already has the correct offset.
    val rows = state.messages
    // DiffUtil can coalesce a send and its acknowledgement before either reaches the screen.
    val previous = messages.currentList
    val arrival = arrivalStart(previous, rows, wasEmpty)
    val atBottom = !newer && !list.canScrollVertically(1)
    if (sending.submit(displayed, rows)) {
      restore = null
      presenter.history.remember(key, null)
      if (null != friendId) {
        presenter.direct.anchor = 0L
      }
      list.stopScroll()
    }
    val follow = !previewing && (previous.isEmpty() || (null != arrival && atBottom))
    val generation = scrollGeneration
    displayed = rows
    messages.userId = state.userId
    messages.show(list, rows) {
      if (!started || rows !== displayed || rows.isEmpty() || generation != scrollGeneration) {
        return@show
      }
      val saved = restore
      if (null == saved && !sending.pinned && !follow && (!jump || newer)) {
        return@show
      }
      awaitingLayout = true
      val layout = list.layoutManager as LinearLayoutManager
      if (null != saved) {
        layout.scrollToPositionWithOffset(saved.resolve(rows.map { it.id }), saved.offset)
      } else {
        if (sending.pinned && !atBottom) {
          animator.jumpToEnd(list)
        } else if (null != arrival && !jump && !previewing && atBottom) {
          animator.arriving(list, arrival)
        }
        if (!sending.pinned || !atBottom || null != arrival || null == layout.findViewByPosition(rows.lastIndex)) {
          list.scrollToPosition(rows.lastIndex)
        }
      }
      list.doOnPreDraw {
        if (generation != scrollGeneration || !started) {
          return@doOnPreDraw
        }
        awaitingLayout = false
        if (rows !== displayed) {
          return@doOnPreDraw
        }
        if (null == saved && !sending.pinned) {
          // A resized composer or a changed time footer can leave the last row partly visible.
          alignTail(rows.lastIndex)
        }
        restore = null
        jump = false
        remember()
      }
    }
  }
}
