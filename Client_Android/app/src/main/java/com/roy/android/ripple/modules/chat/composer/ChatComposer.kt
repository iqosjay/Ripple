package com.roy.android.ripple.modules.chat.composer

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputType
import android.text.format.DateUtils
import android.view.Gravity
import android.view.KeyEvent
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.isVisible
import androidx.core.view.updateLayoutParams
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient.ChatAction
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.chat.ChatViewCache
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.chat.recording.HoldToRecord
import com.roy.android.ripple.modules.chat.recording.RecordModeDrawable
import com.roy.android.ripple.modules.chat.recording.RecordOverlay
import com.roy.android.ripple.modules.chat.recording.RecordingCamera
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.media.ChatPlayback
import com.roy.android.ripple.modules.media.audioTime
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi

enum class MediaChoice { IMAGE, VOICE, VIDEO }

internal interface MediaPicker {
  fun chooseMedia(choice: MediaChoice)
}

internal class ChatComposer(
  private val context: Context,
  private val presenter: ChatPresenter,
  private val playback: ChatPlayback,
  target: ChatTarget,
  cache: ChatViewCache
) {
  var onScrollToLatest: (() -> Unit)? = null
  var onPreviewDraft: ((ChatAttachment, ImageView) -> Unit)? = null

  private val picker = context.themeHost() as MediaPicker
  private val groupId = target.groupId
  private val friendId = target.friendId
  private val colors = context.palette()
  private val ink = colors.text
  private val size = 48.dpi
  private val corner = 12.dpf
  private val mode = RecordModeDrawable(24.dpi, colors.muted)
  private val face = EmojiKeyboardDrawable(24.dpi, colors.muted)
  private val action = SendDrawable(mode, 40.dpi, colors.brand, colors.onBrand)
  val layers = FrameLayout(context)
  private val overlay = lazy(LazyThreadSafetyMode.NONE) {
    RecordOverlay(context).also { layers.addView(it, MATCH_PARENT, MATCH_PARENT) }
  }
  private val camera = lazy(LazyThreadSafetyMode.NONE) {
    RecordingCamera(context).also { layers.addView(it.root, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT)) }
  }
  val covered get() = (camera.isInitialized() && camera.value.root.isVisible) || (overlay.isInitialized() && overlay.value.isVisible)
  private var state = ChatState(presenter.userId)
  private var bindingDraft = false
  // Keep keystrokes local during typing. Leaving the room still flushes immediately.
  private val publishDraft = Runnable {
    val room = friendId ?: groupId?.let { -it } ?: return@Runnable
    presenter.history.drafts.dialogs.flush(room)
  }
  private var draft: String
    get() = when {
      null != friendId -> presenter.direct.draft(friendId)
      null != groupId  -> presenter.groups.draft(groupId)
      else             -> ""
    }
    set(value) {
      when {
        null != friendId -> presenter.direct.edit(friendId, value)
        null != groupId  -> presenter.groups.edit(groupId, value)
        else             -> Unit
      }
    }

  private fun button(icon: Int, label: Int) = AppCompatImageButton(context).apply {
    this.isFocusable = true
    this.setImageResource(icon)
    this.setColorFilter(colors.muted)
    this.contentDescription = context.getString(label)
    val tint = ColorStateList.valueOf(MaterialColors.compositeARGBWithAlpha(ink, 42))
    this.background = RippleDrawable(tint, null, null).apply {
      this.radius = 20.dpi
    }
    this.setPadding(0, 0, 0, 0)
  }

  private val send: AppCompatImageButton = button(R.drawable.ic_chat_send, R.string.chat_send).apply {
    this.clearColorFilter()
    this.scaleType = ImageView.ScaleType.CENTER
    this.setImageDrawable(action)
    val ripple = this.background
    this.background = null
    this.foreground = ripple
    this.setOnClickListener {
      if (record.locked) {
        record.finish(true)
      } else if (canRecord()) {
        record.switchMode()
      } else if (null != groupId && null == state.attachment) {
        presenter.groups.send(groupId)
      } else if (null != friendId && null == state.attachment) {
        presenter.chatAction(friendId, ChatAction.IDLE)
        presenter.direct.send(friendId, presenter.userId)
      } else {
        playback.unbind(label)
        presenter.send()
      }
    }
  }
  private val emoji = button(R.drawable.ic_chat_emoji, R.string.emoji_open).apply {
    this.clearColorFilter()
    this.setImageDrawable(face)
    this.setOnClickListener { togglePanel() }
  }
  private val attach = button(R.drawable.ic_chat_attach, R.string.chat_attach_photo).apply {
    this.setOnClickListener {
      hideKeyboard()
      picker.chooseMedia(MediaChoice.IMAGE)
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
    this.background = GradientDrawable().apply {
      this.setColor(this@ChatComposer.colors.surface)
      this.cornerRadius = corner
    }
    this.clipToOutline = true
  }
  private val photoTarget = FrameLayout(context).apply {
    this.addView(photo, FrameLayout.LayoutParams(size - 12.dpi, size - 12.dpi, Gravity.CENTER))
  }
  private val label = TextView(context).apply {
    this.gravity = Gravity.CENTER_VERTICAL
    this.minimumHeight = size
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
    this.setTextColor(colors.actionText)
    this.setPaddingRelative(8.dpi, 0, 0, 0)
  }
  private val input = cache.input(context).apply {
    this.background = null
    this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
    this.setHint(R.string.chat_hint)
    this.setTextColor(ink)
    this.setHintTextColor(colors.muted)
    this.setPadding(4.dpi, 7.dpi, 4.dpi, 7.dpi)
    this.gravity = Gravity.CENTER_VERTICAL or Gravity.START
    this.minHeight = size
    this.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_MULTI_LINE
    this.setHorizontallyScrolling(false)
    // Let the editor scroll before a large font or a landscape keyboard crowds the message list.
    this.maxLines = (resources.configuration.screenHeightDp.dpi / 4 / lineHeight.coerceAtLeast(1)).coerceIn(1, 5)
    this.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    EmojiText.attach(this)
    this.doAfterTextChanged {
      val value = it.toString()
      removeCallbacks(publishDraft)
      if (!bindingDraft && draft != value) {
        draft = value
        friendId?.let { peer -> presenter.chatAction(peer, if (value.isBlank()) { ChatAction.IDLE } else { ChatAction.TYPING }) }
        if (value.isNotEmpty()) {
          postDelayed(publishDraft, 1_100L)
        }
      }
      updateSend()
    }
  }

  private val keyboard = ChatKeyboard(context, input) { show ->
    emoji.let {
      face.transition.change(show, it.isShown)
      it.contentDescription = context.getString(if (show) { R.string.emoji_keyboard } else { R.string.emoji_open })
    }
  }

  private val bar = LinearLayout(context).apply {
    this.isBaselineAligned = false
    this.gravity = Gravity.BOTTOM
    this.elevation = 1.dpf
    this.background = GradientDrawable().apply {
      this.setColor(this@ChatComposer.colors.containerHighest)
      this.cornerRadius = corner
    }
    this.addView(emoji, size, size)
    this.addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(attach, size, size)
    this.addView(photoTarget, size, size)
    this.addView(label, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    this.addView(review, size, size)
    this.addView(cancel, size, size)
    this.addView(send, size, size)
  }

  val root = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.clipToPadding = false
    this.setBackgroundColor(colors.chatBackground)
    this.addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
      this.setMargins(12.dpi, 4.dpi, 12.dpi, 8.dpi)
    })
    this.addView(keyboard.space, MATCH_PARENT, 0)
  }

  private val record = HoldToRecord(send, overlay, camera, presenter, ::canRecord, picker::chooseMedia).apply {
    this.onStart = ::beginRecording
    this.onCapture = { video ->
      val kind = when (video) {
        true  -> ChatAction.VIDEO
        false -> ChatAction.AUDIO
        null  -> ChatAction.IDLE
      }
      friendId?.let { peer -> presenter.chatAction(peer, kind) }
    }
    this.onMode = ::updateMode
    this.onClock = { elapsed -> label.text = context.getString(R.string.voice_elapsed, DateUtils.formatElapsedTime(elapsed / 1000L)) }
  }

  val recording get() = record.active || record.tracking || record.finishing

  private fun beginRecording() {
    playback.stop()
    val offset = keyboard.space.height
    overlay.value.translationY = -offset.toFloat()
    if (record.video) {
      camera.value.root.updateLayoutParams<FrameLayout.LayoutParams> {
        bottomMargin = offset + bar.height + 12.dpi
      }
    }
  }

  private fun canRecord() = draft.isBlank() && !state.preparing && !state.sending && null == state.attachment

  private fun togglePanel() {
    if (0 == keyboard.space.height) {
      onScrollToLatest?.invoke()
    }
    keyboard.toggle()
  }

  fun hideKeyboard() = keyboard.hide()

  fun consumeBack(): Boolean {
    if (record.active || record.tracking) {
      record.cancel()
      return true
    }
    if (keyboard.showing) {
      hideKeyboard()
      return true
    }
    // Back leaves the draft intact. Only the explicit discard button removes the attachment.
    return false
  }

  private fun updateSend() {
    val idle = !record.active && canRecord()
    val enabled = when {
      record.active -> !record.finishing
      idle          -> true
      else          -> state.online && !state.sending && !state.preparing && (null != state.attachment || draft.isNotBlank())
    }
    record.allowHandsFree(idle)
    send.let {
      it.isEnabled = enabled
      it.alpha = if (enabled) { 1f } else { 0.38f }
      mode.setVideo(record.video, idle && it.isShown)
      action.transition.change(!idle, it.isShown && it.isLaidOut)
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
    photo.setImageBitmap(media?.preview)
    photoTarget.let { target ->
      target.isVisible = null != media?.preview
      target.contentDescription = context.getText(if ("video/mp4" == media?.mimeType) { R.string.video_play } else { R.string.chat_preview_photo })
      target.setOnClickListener(null)
      target.isClickable = false
      target.isFocusable = null != onPreviewDraft && null != media?.preview && !state.sending
      if (null != media?.preview && !state.sending) {
        target.setOnClickListener { onPreviewDraft?.invoke(media, photo) }
        target.isClickable = null != onPreviewDraft
      }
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
        label.setOnClickListener { photoTarget.performClick() }
      }
      null != media.preview               -> label.text = null
      else                                -> {
        label.text = context.getString(R.string.media_play, context.audioTime(media.durationMs))
        label.setOnClickListener { playback.toggle(label, media.durationMs) { media.data } }
      }
    }
    label.isFocusable = label.isClickable
    updateSend()
  }

  fun render(next: ChatState) {
    val previous = state
    state = next
    input.let {
      if (it.text.toString() != draft) {
        if (!record.active) {
          friendId?.let { peer -> presenter.chatAction(peer, ChatAction.IDLE) }
        }
        bindingDraft = true
        try {
          it.setText(draft)
          it.setSelection(it.length())
        } finally {
          bindingDraft = false
        }
      }
    }
    if (previous.attachment !== next.attachment || previous.preparing != next.preparing || previous.sending != next.sending) {
      updateMode()
    } else {
      updateSend()
    }
  }

  init {
    input.setOnClickListener { keyboard.showKeyboard() }
    input.setOnKeyListener { _, code, event ->
      if (code != KeyEvent.KEYCODE_ENTER && code != KeyEvent.KEYCODE_NUMPAD_ENTER ||
        !event.hasModifiers(KeyEvent.META_CTRL_ON) || 0 <= BaseInputConnection.getComposingSpanStart(input.editableText)) {
        return@setOnKeyListener false
      }
      if (KeyEvent.ACTION_DOWN == event.action && 0 == event.repeatCount && send.isEnabled && !canRecord() && !record.active) {
        send.performClick()
      }
      true
    }
    record.bind()
    updateMode()
  }

  fun start() = keyboard.start()

  fun stop() {
    input.removeCallbacks(publishDraft)
    record.cancel()
    keyboard.stop()
    action.transition.finish()
    face.transition.finish()
    mode.jumpToCurrentState()
  }

  fun close() {
    input.removeCallbacks(publishDraft)
    record.close()
    mode.jumpToCurrentState()
    EmojiText.release(input)
  }
}
