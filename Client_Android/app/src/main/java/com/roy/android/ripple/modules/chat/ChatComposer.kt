package com.roy.android.ripple.modules.chat

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputType
import android.text.format.DateUtils
import android.view.Gravity
import android.view.KeyEvent
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.view.updateLayoutParams
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.chat.emoji.EmojiPanel
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost

internal enum class MediaChoice { IMAGE, VOICE, VIDEO }

internal class ChatComposer(
  private val context: Context,
  private val presenter: ChatPresenter,
  private val playback: ChatPlayback,
  private val choose: (MediaChoice) -> Unit,
  private val scroll: () -> Unit,
  private val previewVideo: (ByteArray) -> Unit
) {
  private val colors = context.palette()
  private val ink = colors.text
  private val size = context.chatDp(48)
  private val panel = EmojiPanel(context)
  val overlay = RecordOverlay(context)
  val camera = RecordingCamera(context)
  private var state = ChatState(presenter.userId)
  private val keyboard get() = WindowCompat.getInsetsController(context.themeHost().window, input)

  private fun button(icon: Int, label: Int, accent: Boolean = false) = AppCompatImageButton(context).apply {
    val tint = if (accent) { colors.onAction } else { colors.muted }
    this.setImageResource(icon)
    this.setColorFilter(tint)
    this.contentDescription = context.getString(label)
    val circle = GradientDrawable().apply {
      this.shape = GradientDrawable.OVAL
      this.setColor(if (accent) { this@ChatComposer.colors.action } else { Color.TRANSPARENT })
    }
    this.background = RippleDrawable(ColorStateList.valueOf(MaterialColors.compositeARGBWithAlpha(tint, 48)), circle, null)
    this.setPadding(0, 0, 0, 0)
  }

  private val send: AppCompatImageButton = button(R.drawable.ic_chat_send, R.string.chat_send, true).apply {
    this.setOnClickListener {
      if (record.locked) {
        record.finish(true)
      } else if (canRecord()) {
        record.switchMode()
      } else {
        playback.unbind(label)
        presenter.send()
      }
    }
  }
  private val emoji = button(R.drawable.ic_chat_emoji, R.string.emoji_open).apply {
    this.setOnClickListener { showPanel(!panel.isVisible, panel.isVisible) }
  }
  private val attach = button(R.drawable.ic_chat_attach, R.string.media_image).apply {
    this.setOnClickListener {
      hideKeyboard()
      choose(MediaChoice.IMAGE)
    }
  }
  private val cancel = button(R.drawable.ic_bar_close, R.string.media_cancel).apply {
    this.setOnClickListener {
      if (record.active) {
        record.cancel()
      } else {
        presenter.clearAttachment()
      }
    }
  }
  private val review = button(R.drawable.ic_chat_stop, R.string.media_finish).apply {
    this.setOnClickListener { record.finish(false) }
  }
  private val photo = ImageView(context).apply {
    this.scaleType = ImageView.ScaleType.CENTER_CROP
    this.contentDescription = context.getString(R.string.media_image)
  }
  private val label = TextView(context).apply {
    this.gravity = Gravity.CENTER_VERTICAL
    this.minimumHeight = size
    this.setTextColor(colors.actionText)
    this.setPaddingRelative(context.chatDp(8), 0, 0, 0)
  }
  private val input = AppCompatEditText(context).apply {
    this.background = GradientDrawable().apply {
      this.setColor(MaterialColors.layer(this@ChatComposer.colors.surface, ink, 0.06f))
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
    this.setOnClickListener {
      if (panel.isVisible) {
        showPanel(false, true)
      }
    }
    EmojiText.attach(this)
    this.doAfterTextChanged {
      presenter.draft = it.toString()
      updateSend()
    }
  }

  private val bar = LinearLayout(context).apply {
    this.gravity = Gravity.BOTTOM
    this.setPadding(context.chatDp(4), context.chatDp(8), context.chatDp(8), context.chatDp(8))
    this.addView(emoji, size, size)
    this.addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(attach, size, size)
    this.addView(photo, size, size)
    this.addView(label, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(review, size, size)
    this.addView(cancel, size, size)
    this.addView(send, size, size)
  }

  val root = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.elevation = context.chatDp(4).toFloat()
    this.setBackgroundColor(colors.surface)
    this.addView(bar, MATCH_PARENT, WRAP_CONTENT)
    panel.let {
      it.isVisible = false
      it.bind(input)
    }
    val height = (context.resources.configuration.screenHeightDp * 0.36f).toInt().coerceIn(144, 320)
    this.addView(panel, MATCH_PARENT, context.chatDp(height))
  }

  private val record: HoldToRecord = HoldToRecord(
    send,
    overlay,
    camera,
    presenter,
    ::canRecord,
    choose,
    ::beginRecording,
    ::updateMode,
    { elapsed -> label.text = context.getString(R.string.voice_elapsed, DateUtils.formatElapsedTime(elapsed / 1000L)) }
  )

  private fun beginRecording() {
    playback.stop()
    val offset = if (panel.isVisible) { panel.height } else { 0 }
    overlay.translationY = -offset.toFloat()
    camera.root.updateLayoutParams<FrameLayout.LayoutParams> {
      bottomMargin = offset + context.chatDp(64)
    }
  }

  private fun canRecord() = presenter.draft.isBlank() && !state.preparing && !state.sending && null == state.attachment

  private fun showPanel(show: Boolean, openKeyboard: Boolean) {
    input.showSoftInputOnFocus = !show
    panel.isVisible = show
    emoji.let {
      it.setImageResource(if (show) { R.drawable.ic_chat_keyboard } else { R.drawable.ic_chat_emoji })
      it.contentDescription = context.getString(if (show) { R.string.emoji_keyboard } else { R.string.emoji_open })
    }
    if (show || openKeyboard) {
      input.requestFocus()
      scroll()
    }
    if (openKeyboard) {
      keyboard.show(WindowInsetsCompat.Type.ime())
    } else {
      keyboard.hide(WindowInsetsCompat.Type.ime())
    }
  }

  fun hideKeyboard() = showPanel(false, false)

  fun consumeBack(): Boolean {
    if (record.active || record.tracking) {
      record.cancel()
      return true
    }
    if (panel.isVisible) {
      hideKeyboard()
      return true
    }
    if (!state.sending && (state.preparing || null != state.attachment)) {
      presenter.clearAttachment()
      return true
    }
    return false
  }

  private fun updateSend() {
    val idle = !record.active && canRecord()
    val enabled = when {
      record.active -> !record.finishing
      idle          -> true
      else          -> state.online && !state.sending && !state.preparing && (null != state.attachment || presenter.draft.isNotBlank())
    }
    send.let {
      it.isEnabled = enabled
      it.alpha = if (enabled) { 1f } else { 0.38f }
      val icon = when {
        !idle        -> R.drawable.ic_chat_send
        record.video -> R.drawable.ic_chat_video
        else         -> R.drawable.ic_chat_mic
      }
      it.setImageResource(icon)
      val description = when {
        !idle        -> R.string.chat_send
        record.video -> R.string.video_hold
        else         -> R.string.voice_hold
      }
      it.contentDescription = context.getString(description)
    }
  }

  private fun updateMode() {
    val media = state.attachment
    val holding = record.active && !record.locked && !record.finishing
    val composing = !record.locked && !record.finishing && !state.preparing && null == media
    // Keep the original button in the hierarchy until Android delivers ACTION_UP or CANCEL.
    bar.alpha = if (holding) { 0f } else { 1f }
    bar.keepScreenOn = record.active
    emoji.isVisible = composing
    input.isVisible = composing
    attach.let {
      it.isVisible = composing
      it.isEnabled = !state.sending
    }
    review.isVisible = record.locked && !record.finishing
    cancel.isVisible = !composing && !state.sending && !record.finishing
    photo.let {
      it.isVisible = null != media?.preview
      it.setImageBitmap(media?.preview)
    }
    label.isVisible = !composing
    playback.unbind(label)
    label.setOnClickListener(null)
    label.isClickable = false
    when {
      record.finishing || state.preparing -> label.setText(R.string.media_loading)
      record.locked                       -> label.setText(R.string.media_recording)
      null == media                       -> Unit
      state.sending                       -> label.setText(R.string.media_sending)
      "video/mp4" == media.mimeType       -> {
        label.setText(R.string.video_play)
        label.setOnClickListener { previewVideo(media.data) }
      }
      null != media.preview               -> label.setText(R.string.media_image)
      else                                -> {
        label.text = context.getString(R.string.media_play, audioTime(media.durationMs))
        label.setOnClickListener { playback.toggle(label, media.durationMs) { media.data } }
      }
    }
    updateSend()
  }

  fun render(next: ChatState) {
    val previous = state
    state = next
    input.let {
      if (it.text.toString() != presenter.draft) {
        it.setText(presenter.draft)
        it.setSelection(it.length())
      }
    }
    if (previous.attachment !== next.attachment || previous.preparing != next.preparing || previous.sending != next.sending) {
      updateMode()
    } else {
      updateSend()
    }
  }

  init {
    record.bind()
    updateMode()
  }

  fun stop() {
    record.cancel()
    hideKeyboard()
  }

  fun close() {
    record.close()
  }
}
