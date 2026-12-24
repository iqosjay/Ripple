package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.widgets.ActionbarState

internal class ChatActivity(presenter: ChatPresenter) :
  BaseActivity<ChatPresenter>(ROUTE, presenter, R.string.chat_dialogs), ChatPresenter.View {
  companion object {
    const val ROUTE = "chat"
  }

  private lateinit var notice: ChatNotice
  private lateinit var messages: ChatMessageAdapter
  private lateinit var list: RecyclerView
  private lateinit var empty: TextView
  private lateinit var latest: AppCompatImageButton
  private lateinit var input: AppCompatEditText
  private lateinit var send: AppCompatImageButton
  private var available = false
  private var displayed = emptyList<ChatMessage>()

  override fun configureActionbar() {
    super.configureActionbar()
    val peer = demoPeer(presenter.userId)
    val name = context.getString(demoName(peer))
    actionbar.let {
      it.title = name
      it.avatar = ActionbarState.Avatar(peer, name)
    }
  }

  override fun createBody(): View {
    notice = ChatNotice(context, presenter::retry)
    messages = ChatMessageAdapter(context)
    val history = historyView()
    val composer = composerView()
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(notice.root, MATCH_PARENT, WRAP_CONTENT)
      this.addView(history, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      this.addView(composer, MATCH_PARENT, WRAP_CONTENT)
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
      this.elevation = context.chatDp(4).toFloat()
      this.setOnClickListener { scrollToLatest() }
    }
    empty = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(MaterialColors.compositeARGBWithAlpha(ink, 175))
      this.gravity = Gravity.CENTER
      this.setPadding(context.chatDp(24), 0, context.chatDp(24), 0)
    }
    list = RecyclerView(context).apply {
      this.layoutManager = LinearLayoutManager(context).apply {
        this.stackFromEnd = true
      }
      this.adapter = messages
      this.itemAnimator = null
      this.clipToPadding = false
      this.setPadding(0, context.chatDp(8), 0, context.chatDp(8))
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
      this.addView(latest, FrameLayout.LayoutParams(context.chatDp(48), context.chatDp(48), Gravity.BOTTOM or Gravity.END).apply {
        this.marginEnd = context.chatDp(12)
        this.bottomMargin = context.chatDp(12)
      })
    }
  }

  private fun composerView(): View {
    val colors = context.palette()
    val ink = colors.text
    send = circleButton(R.drawable.ic_chat_send, R.string.chat_send, colors.action, colors.onAction).apply {
      this.setOnClickListener { presenter.send() }
    }
    input = AppCompatEditText(context).apply {
      this.background = GradientDrawable().apply {
        this.setColor(MaterialColors.layer(colors.surface, ink, 0.06f))
        this.cornerRadius = context.chatDp(24).toFloat()
      }
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setHint(R.string.chat_hint)
      this.setTextColor(ink)
      this.setHintTextColor(MaterialColors.compositeARGBWithAlpha(ink, 150))
      this.setPadding(context.chatDp(16), context.chatDp(10), context.chatDp(16), context.chatDp(10))
      this.gravity = Gravity.CENTER_VERTICAL or Gravity.START
      this.minimumHeight = context.chatDp(48)
      // Allow visual wrapping while keeping the keyboard's send action for the single-line protocol.
      this.setHorizontallyScrolling(false)
      this.maxLines = 4
      this.setRawInputType(InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES)
      this.imeOptions = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_EXTRACT_UI
      this.setOnEditorActionListener { _, action, event ->
        if (EditorInfo.IME_ACTION_SEND == action || KeyEvent.KEYCODE_ENTER == event?.keyCode) {
          if (send.isEnabled && (null == event || KeyEvent.ACTION_DOWN == event.action && 0 == event.repeatCount)) {
            send.performClick()
          }
          true
        } else {
          false
        }
      }
      this.doAfterTextChanged {
        presenter.draft = it.toString()
        updateSend()
      }
    }
    return LinearLayout(context).apply {
      this.gravity = Gravity.BOTTOM
      this.setBackgroundColor(colors.surface)
      this.elevation = context.chatDp(4).toFloat()
      this.setPadding(context.chatDp(12), context.chatDp(8), context.chatDp(12), context.chatDp(8))
      this.addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply {
        this.marginEnd = context.chatDp(8)
      })
      this.addView(send, context.chatDp(48), context.chatDp(48))
    }
  }

  private fun updateSend() {
    send.let {
      it.isEnabled = available && presenter.draft.isNotBlank()
      it.alpha = if (it.isEnabled) { 1f } else { 0.38f }
    }
  }

  private fun scrollToLatest() {
    if (0 < messages.itemCount) {
      list.scrollToPosition(messages.itemCount - 1)
    }
  }

  override fun onStart() = presenter.attach(this)

  override fun onStop() {
    presenter.detach(this)
    val window = context.themeHost().window
    WindowCompat.getInsetsController(window, input).hide(WindowInsetsCompat.Type.ime())
  }

  override fun render(state: ChatState) {
    val peer = context.getString(demoName(demoPeer(state.userId)))
    notice.render(state)
    available = state.online && !state.sending
    input.let {
      if (it.text.toString() != presenter.draft) {
        it.setText(presenter.draft)
        it.setSelection(it.length())
      }
    }
    updateSend()
    empty.let {
      it.isVisible = state.online && state.messages.isEmpty()
      it.text = context.getString(R.string.chat_empty, peer)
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
