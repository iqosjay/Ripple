package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.group.GroupDetailActivity
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class ChatActivity(override val presenter: ChatPresenter, private val target: ChatTarget, private val choose: (MediaChoice) -> Unit) :
  BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = target.route
  override val titleRes = R.string.chat_dialogs

  private lateinit var notice: ChatNotice
  private lateinit var messages: ChatMessageAdapter
  private lateinit var visible: VisibleMessages
  private lateinit var list: RecyclerListView
  private lateinit var latest: AppCompatImageButton
  private lateinit var composer: ChatComposer
  private lateinit var playback: ChatPlayback
  private lateinit var preview: ChatMediaPreview
  private val scope = MainScope()
  private var menu: Job? = null
  private var selected: Long? = null
  private var started = false
  private var leaving = false
  private var unread = 0
  private var nickname = target.name
  private var online = false
  private var displayed = emptyList<ChatMessage>()
  private val groupId = (target as? ChatTarget.Group)?.id
  private val friendId = (target as? ChatTarget.Private)?.takeIf { it.email }?.id
  private var earlier: MaterialButton? = null

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) {
      if (!consumeBack()) {
        finish()
      }
    }
    actionbar.let {
      it.title = target.name
      val photo = if (target is ChatTarget.Private) { presenter.profile(target.id)?.photo } else { presenter.groups.threads[target.id]?.photo }
      it.avatar = ActionbarState.Avatar(groupId?.let { id -> -id } ?: target.id, nickname, ::openDetails, photo)
    }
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
    notice = ChatNotice(context, presenter::retry)
    playback = ChatPlayback(context)
    messages = ChatMessageAdapter(context, presenter, playback, groupId, ::showMedia, ::showMenu)
    val history = historyView()
    preview = ChatMediaPreview(context, presenter) { id -> messages.thumbnail(list, id) }
    composer = ChatComposer(context, presenter, playback, choose, ::scrollToLatest, groupId, friendId) { data ->
      playback.stop()
      messages.finishSelection()
      preview.openDraft(data)
    }
    visible = VisibleMessages(list, target.id, ::uncovered) {
      if (null != friendId) {
        presenter.direct.visible(friendId, it)
      } else {
        presenter.reportVisible(this, it)
      }
    }
    val chat = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      if (null != groupId || null != friendId) {
        val load = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
          this.setText(R.string.group_earlier)
          this.setTextColor(context.palette().actionText)
          this.setOnClickListener {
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
      this.addView(composer.camera.root, MATCH_PARENT, MATCH_PARENT)
      this.addView(composer.overlay, MATCH_PARENT, MATCH_PARENT)
      this.addView(preview.root, MATCH_PARENT, MATCH_PARENT)
      if (null == groupId) {
        actionbar.privateChatBody = this
      }
    }
  }

  private fun uncovered() = started && !leaving && 0 < unread && null == selected && 1f <= (actionbar.privateChatBody?.alpha ?: 0f) &&
    !preview.root.isVisible && !composer.camera.root.isVisible && !composer.overlay.isVisible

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
          } else {
            presenter.delete(this@ChatActivity, row.id, MessageMenu.FOR_EVERYONE == action)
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
    val ink = colors.text
    latest = circleButton(R.drawable.ic_chat_latest, R.string.chat_latest, colors.surface, ink).apply {
      this.isVisible = false
      this.elevation = 4.dpf
      this.setOnClickListener { scrollToLatest() }
    }
    list = RecyclerListView(context).apply {
      this.isEmptyViewEnabled = false
      this.layoutManager = LinearLayoutManager(context).apply {
        this.stackFromEnd = true
      }
      this.adapter = messages
      this.itemAnimator = null
      this.clipToPadding = false
      this.setPadding(0, 8.dpi, 0, 8.dpi)
      this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
        override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
          latest.isVisible = recyclerView.canScrollVertically(1)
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
    if (preview.root.isVisible) {
      preview.dismiss()
      return true
    }
    return messages.finishSelection() || composer.consumeBack()
  }

  private fun showMedia(row: ChatMessage) {
    if (!started || preview.root.isVisible || null == displayed.message(row.id)) {
      return
    }
    list.stopScroll()
    messages.finishSelection()
    composer.hideKeyboard()
    playback.stop()
    preview.open(row)
  }

  private fun scrollToLatest() {
    if (0 < messages.itemCount) {
      list.scrollToPosition(messages.itemCount - 1)
    }
  }

  override fun onStart() {
    started = true
    composer.start()
    presenter.groups.select(groupId ?: 0)
    presenter.selectDirect(friendId ?: 0)
    presenter.attach(this)
    messages.resume(list)
    if (null == groupId) {
      visible.start()
    }
  }

  override fun onStop() {
    started = false
    leaving = false
    if (null == groupId) {
      visible.stop()
    }
    menu?.cancel()
    menu = null
    selected = null
    presenter.detach(this)
    notice.finishAnimation()
    preview.hide()
    composer.stop()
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
    preview.close()
  }

  override fun render(state: ChatState) {
    if (null != friendId) {
      val direct = presenter.direct
      val contact = presenter.contacts.friend(friendId)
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
        state.userId, messages = direct.messages, online = state.online && null != contact,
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
        state.userId, messages = thread?.messages.orEmpty(), online = state.online && null != thread,
        sending = groups.sending(groupId), status = status
      )
      notice.render(group)
      messages.members(thread?.members.orEmpty())
      composer.render(group)
      showMessages(group)
      return
    }
    notice.render(state)
    composer.render(state)
    if (state.online && !online) {
      messages.retryVisibleMedia(list)
    }
    online = state.online
    unread = state.visibleUnread
    val profile = state.profiles.entries[target.id]
    val name = profile?.name ?: context.getString(demoName(target.id))
    if (nickname != name || actionbar.avatar?.photo !== profile?.photo) {
      nickname = name
      actionbar.let {
        it.avatar = ActionbarState.Avatar(target.id, name, ::openDetails, profile?.photo)
        it.title = name
      }
    }
    showMessages(state)
  }

  private fun showMessages(state: ChatState) {
    list.let {
      it.emptyState = RecyclerListView.EmptyState(
        R.drawable.ic_chat_emoji, context.getString(R.string.chat_empty, nickname), context.getText(R.string.list_chat_hint)
      )
      it.isEmptyViewEnabled = state.online && state.messages.isEmpty()
    }
    if (displayed == state.messages) {
      return
    }
    if (selected?.let { null == state.messages.message(it) } ?: false) {
      menu?.cancel()
    }
    if (preview.messageId?.let { null == state.messages.message(it) } ?: false) {
      preview.hide()
    }
    // A receipt or deletion must not pull a reader away from earlier history.
    val last = state.messages.lastOrNull()
    val appended = null != last && (displayed.lastOrNull()?.id ?: 0L) < last.id
    val follow = appended && !preview.root.isVisible && (displayed.isEmpty() || !list.canScrollVertically(1) || last?.sender == state.userId)
    displayed = state.messages
    messages.let {
      it.userId = state.userId
      it.show(list, displayed) {
        if (started && follow && list.isAttachedToWindow && list.isShown) {
          scrollToLatest()
        }
      }
    }
  }
}
