package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.isVisible
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.group.GroupDetailActivity
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dp
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.MenuDrawable
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class ChatActivity(override val presenter: ChatPresenter, private val target: ChatTarget, private val choose: (MediaChoice) -> Unit) :
  BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = target.route
  override val titleRes = R.string.chat_dialogs

  private lateinit var notice: ChatNotice
  private lateinit var messages: ChatMessageAdapter
  private lateinit var list: RecyclerView
  private lateinit var empty: TextView
  private lateinit var latest: AppCompatImageButton
  private lateinit var composer: ChatComposer
  private lateinit var playback: ChatPlayback
  private lateinit var videos: RoundVideoPlayer
  private lateinit var preview: ImageView
  private lateinit var progress: ProgressBar
  private val scope = MainScope()
  private var loading: Job? = null
  private var online = false
  private var displayed = emptyList<ChatMessage>()

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) {
      if (!consumeBack()) {
        finish()
      }
    }
    actionbar.let {
      it.title = target.name
      it.avatar = ActionbarState.Avatar(target.id, target.name, ::openDetails)
      it.action(R.id.bar_action, R.drawable.ic_theme_more, context.getString(R.string.chat_more), ::openDetails)
    }
  }

  private fun openDetails() {
    val details = when (target) {
      is ChatTarget.Private -> ProfileActivity(target.id)
      is ChatTarget.Group   -> groupDetails(target.id) ?: return
    }
    presentActivity(details)
  }

  fun groupDetails(id: Int): GroupDetailActivity? {
    val group = target as? ChatTarget.Group ?: return null
    if (id != group.id) {
      return null
    }
    return GroupDetailActivity(group.id, group.name, group.repository, ::groupExited)
  }

  private fun groupExited(id: Int) {
    if (target is ChatTarget.Group && target.id == id) {
      presenter.selectedGroup = null
      finish()
    }
  }

  override fun createBody(): View {
    // The current transport carries a single private conversation. Never bind it to a group.
    if (target is ChatTarget.Group) {
      return TextView(context).apply {
        this.gravity = Gravity.CENTER
        this.setTextColor(context.palette().muted)
        this.setText(R.string.chat_group_unavailable)
      }
    }
    notice = ChatNotice(context, presenter::retry)
    playback = ChatPlayback(context)
    videos = RoundVideoPlayer(context)
    messages = ChatMessageAdapter(context, presenter, playback, ::showPhoto)
    val history = historyView()
    composer = ChatComposer(context, presenter, playback, choose, ::scrollToLatest) { data ->
      playback.stop()
      videos.open { data }
    }
    val chat = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      this.addView(history, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(composer.root, MATCH_PARENT, WRAP_CONTENT)
    }
    preview = ImageView(context).apply {
      this.isVisible = false
      this.setBackgroundColor(android.graphics.Color.BLACK)
      this.contentDescription = context.getString(R.string.media_close)
      this.setOnClickListener { hidePhoto() }
    }
    progress = ProgressBar(context).apply {
      this.isVisible = false
      this.contentDescription = context.getString(R.string.media_loading)
    }
    return FrameLayout(context).apply {
      this.addView(chat, MATCH_PARENT, MATCH_PARENT)
      this.addView(composer.camera.root, MATCH_PARENT, MATCH_PARENT)
      this.addView(composer.overlay, MATCH_PARENT, MATCH_PARENT)
      this.addView(preview, MATCH_PARENT, MATCH_PARENT)
      this.addView(progress, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
      this.addView(videos.root, MATCH_PARENT, MATCH_PARENT)
      actionbar.privateChatBody = this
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
      this.elevation = context.dp(4).toFloat()
      this.setOnClickListener { scrollToLatest() }
    }
    empty = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(MaterialColors.compositeARGBWithAlpha(ink, 175))
      this.gravity = Gravity.CENTER
      this.setPadding(context.dp(24), 0, context.dp(24), 0)
    }
    list = RecyclerView(context).apply {
      this.layoutManager = LinearLayoutManager(context).apply {
        this.stackFromEnd = true
      }
      this.adapter = messages
      this.itemAnimator = null
      this.clipToPadding = false
      this.setPadding(0, context.dp(8), 0, context.dp(8))
      this.addOnScrollListener(object : RecyclerView.OnScrollListener() {
        override fun onScrolled(recyclerView: RecyclerView, dx: Int, dy: Int) {
          latest.isVisible = recyclerView.canScrollVertically(1)
        }
      })
    }
    return FrameLayout(context).apply {
      this.setBackgroundColor(MaterialColors.layer(colors.background, ink, 0.04f))
      this.addView(list, MATCH_PARENT, MATCH_PARENT)
      this.addView(empty, MATCH_PARENT, MATCH_PARENT)
      this.addView(latest, FrameLayout.LayoutParams(context.dp(48), context.dp(48), Gravity.BOTTOM or Gravity.END).apply {
        this.marginEnd = context.dp(12)
        this.bottomMargin = context.dp(12)
      })
    }
  }

  fun consumeBack(): Boolean {
    if (target is ChatTarget.Group) {
      return false
    }
    if (videos.root.isVisible) {
      videos.hide()
      return true
    }
    if (preview.isVisible) {
      hidePhoto()
      return true
    }
    return composer.consumeBack()
  }

  private fun hidePhoto() {
    loading?.cancel()
    loading = null
    progress.isVisible = false
    preview.let {
      it.isVisible = false
      it.setImageDrawable(null)
    }
  }

  private fun showPhoto(row: ChatMessage) {
    hidePhoto()
    composer.hideKeyboard()
    playback.stop()
    if (row.isVideo) {
      videos.open { presenter.download(row) }
      return
    }
    preview.isVisible = true
    progress.isVisible = true
    loading = scope.launch {
      try {
        val data = requireNotNull(presenter.download(row))
        val bitmap = withContext(Dispatchers.Default) { ChatAttachment.decode(data, 2048, row) }
        preview.setImageBitmap(bitmap)
        progress.isVisible = false
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        hidePhoto()
        Toast.makeText(context, R.string.media_failed, Toast.LENGTH_SHORT).show()
      }
    }
  }

  private fun scrollToLatest() {
    if (0 < messages.itemCount) {
      list.scrollToPosition(messages.itemCount - 1)
    }
  }

  override fun onStart() {
    if (target is ChatTarget.Private) {
      composer.start()
      presenter.attach(this)
    }
  }

  override fun onStop() {
    if (target is ChatTarget.Group) {
      return
    }
    presenter.detach(this)
    hidePhoto()
    videos.hide()
    composer.stop()
    playback.stop()
  }

  override fun onDestroy() {
    actionbar.privateChatBody = null
    scope.cancel()
    if (target is ChatTarget.Group) {
      return
    }
    composer.close()
    list.adapter = null
    messages.close()
    playback.close()
    videos.close()
  }

  override fun render(state: ChatState) {
    notice.render(state)
    composer.render(state)
    if (state.online && !online) {
      messages.retryVisibleMedia(list)
    }
    online = state.online
    empty.let {
      it.isVisible = state.online && state.messages.isEmpty()
      it.text = context.getString(R.string.chat_empty, target.name)
    }
    if (displayed == state.messages) {
      return
    }
    // Incoming messages should not displace the history being read.
    val follow = displayed.isEmpty() || !list.canScrollVertically(1) || state.messages.lastOrNull()?.sender == state.userId
    displayed = state.messages
    messages.let {
      it.userId = state.userId
      it.submitList(displayed) {
        if (follow && list.isAttachedToWindow && list.isShown) {
          scrollToLatest()
        }
      }
    }
  }
}
