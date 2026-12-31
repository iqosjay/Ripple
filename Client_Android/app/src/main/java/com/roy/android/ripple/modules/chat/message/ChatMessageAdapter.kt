package com.roy.android.ripple.modules.chat.message

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.view.ActionMode
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.appcompat.widget.AppCompatImageButton
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.call.CallWire
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.chat.ChatViewCache
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.media.ChatPlayback
import com.roy.android.ripple.modules.media.audioTime
import com.roy.android.ripple.modules.media.videoSize
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import java.util.Date
import java.util.TimeZone
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Compare local calendar dates without formatting a hidden date header for every row.
internal fun messageDay(time: Long, zone: TimeZone): Long = Math.floorDiv(time + zone.getOffset(time), DateUtils.DAY_IN_MILLIS)

internal fun showMessageTime(row: ChatMessage, next: ChatMessage?, zone: TimeZone): Boolean {
  if (null == next || row.sender != next.sender || next.time - row.time !in 0L..5L * DateUtils.MINUTE_IN_MILLIS) {
    return true
  }
  return messageDay(row.time, zone) != messageDay(next.time, zone)
}

internal class ChatMessageAdapter(
  context: Context,
  private val presenter: ChatPresenter,
  private val playback: ChatPlayback,
  target: ChatTarget,
  private val cache: ChatViewCache
) : BaseListAdapter<ChatMessage, ChatMessageAdapter.Holder>({ it.rowKey }) {
  var onSender: ((SenderAnchor, AvatarView) -> Unit)? = null
  var onPreview: ((ChatMessage) -> Unit)? = null
  var onRecover: (() -> Unit)? = null
  var onMenu: ((View, ChatMessage, Boolean) -> Unit)? = null

  private val groupId = target.groupId
  private val colors = context.palette()
  private val dateFormat = DateFormat.getMediumDateFormat(context)
  private val timeFormat = DateFormat.getTimeFormat(context)
  private val zone = dateFormat.timeZone
  private val scope = MainScope()
  private var active = false
  private var selection: ActionMode? = null
  private var selectedHolder: Holder? = null
  private var submitted = emptyList<ChatMessage>()
  // The presenter and media cache use chronological IDs. Adapter position zero is the newest row.
  val chronological get() = currentList.asReversed()
  private val peer = target.key
  private val replies = if (1 == target.friendId) { BotReplyText() } else { null }
  var userId = 0

  class Holder(
    root: LinearLayout,
    val bubble: ChatBubble,
    val date: TextView,
    val photo: ImageView,
    val message: TextView,
    val time: TextView,
    val receipt: ImageView?
  ) : RecyclerView.ViewHolder(root) {
    val normalTextColor = message.textColors
    var row: ChatMessage? = null
    var sender: GroupSenderStamp? = null
    var retry: AppCompatImageButton? = null
    var loading: Job? = null
  }

  override fun getItemViewType(position: Int) = if (userId == getItem(position).sender) { 1 } else { 0 }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val holder = cache.row(parent, 1 == viewType)
    if (null != groupId && 0 == viewType) {
      holder.sender = GroupSenderStamp(holder.time)
    }
    val bubble = holder.bubble
    val message = holder.message
    val photo = holder.photo
    val longPress = View.OnLongClickListener {
      if (null != groupId) {
        return@OnLongClickListener false
      }
      val row = holder.row ?: return@OnLongClickListener false
      if (0L > row.id) {
        return@OnLongClickListener false
      }
      val show = onMenu ?: return@OnLongClickListener false
      finishSelection()
      show(bubble, row, false)
      true
    }
    if (null == groupId) {
      // Expose the same confirmation as the text-selection menu without requiring a precision drag.
      val actions = object : View.AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
          super.onInitializeAccessibilityNodeInfo(host, info)
          if (null != onMenu && 0L < (holder.row?.id ?: 0L)) {
            info.addAction(AccessibilityNodeInfo.AccessibilityAction(R.id.chat_delete_message, host.context.getText(R.string.chat_delete_message)))
          }
        }

        override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
          if (R.id.chat_delete_message != action) {
            return super.performAccessibilityAction(host, action, args)
          }
          val row = holder.row ?: return false
          if (!active || 0L >= row.id || RecyclerView.NO_POSITION == holder.bindingAdapterPosition) {
            return false
          }
          val show = onMenu ?: return false
          finishSelection()
          show(bubble, row, true)
          return true
        }
      }
      message.setAccessibilityDelegate(actions)
      photo.setAccessibilityDelegate(actions)
    }
    bubble.setOnLongClickListener(longPress)
    message.customSelectionActionModeCallback = selectionActions(holder)
    message.setOnLongClickListener {
      // TextView needs the unconsumed long press to position its native selection handles.
      !message.isTextSelectable && longPress.onLongClick(it)
    }
    photo.setOnLongClickListener(longPress)
    return holder
  }

  private fun selectionActions(holder: Holder) = object : ActionMode.Callback {
    override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
      if (!active || null == holder.row || !holder.message.isTextSelectable) {
        return false
      }
      selection = mode
      selectedHolder = holder
      if (null != onMenu && null == groupId && 0L < (holder.row?.id ?: 0L)) {
        menu.add(Menu.NONE, R.id.chat_delete_message, Menu.NONE, R.string.chat_delete_message)
      }
      return true
    }

    override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false

    override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
      if (R.id.chat_delete_message != item.itemId) {
        return false
      }
      val row = holder.row
      if (selection === mode && active && null != row) {
        finishSelection()
        onMenu?.invoke(holder.bubble, row, true)
      }
      return true
    }

    override fun onDestroyActionMode(mode: ActionMode) {
      if (selection === mode) {
        selection = null
        selectedHolder = null
      }
    }
  }

  fun finishSelection(): Boolean {
    val mode = selection ?: return false
    selection = null
    selectedHolder = null
    mode.finish()
    return true
  }

  fun thumbnail(list: RecyclerView, id: Long): ImageView? {
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      if (id == holder.row?.id && RecyclerView.NO_POSITION != holder.bindingAdapterPosition && holder.photo.isVisible) {
        return holder.photo
      }
    }
    return null
  }

  fun senderAvatar(list: RecyclerView, anchor: SenderAnchor): AvatarView? {
    val room = presenter.groups.threads[groupId] ?: return null
    // The previous layout can still be attached while the new diff is pending.
    // Validate against the live timeline before taking coordinates from the old holder.
    val rows = presenter.outbox.rows(peer, room.messages)
    val position = anchor.position(rows, zone) ?: return null
    val holder = list.findViewHolderForAdapterPosition(position) as? Holder ?: return null
    if (position != holder.bindingAdapterPosition || holder.row?.id != anchor.message || holder.row?.sender != anchor.user) {
      return null
    }
    return holder.sender?.find(anchor)
  }

  private var roster = emptyMap<Int, String>()
  private var cards = emptyMap<Int, RippleClient.Profile>()
  private var profiles = emptyMap<Int, UserProfile>()

  fun members(names: Map<Int, String>, members: Map<Int, RippleClient.Profile>, entries: Map<Int, UserProfile>) {
    val revised = cards !== members && (cards.size != members.size || members.any { (id, user) -> cards[id]?.revision != user.revision })
    cards = members
    if (names != roster || profiles !== entries || revised) {
      roster = names
      profiles = entries
      if (0 < itemCount) {
        notifyItemRangeChanged(0, itemCount)
      }
    }
  }

  private fun senderName(context: Context, id: Int): String {
    presenter.contacts.friend(id)?.let { return it.remark.ifBlank { it.nickname } }
    if (null != groupId) {
      return roster[id]?.takeIf { it.isNotBlank() } ?: presenter.profile(id)?.name ?: id.toString()
    }
    return presenter.profile(id)?.name ?: context.getString(R.string.profile_name_unavailable)
  }

  private fun bindStamp(holder: Holder, position: Int, row: ChatMessage) {
    val instant = Date(row.time)
    holder.date.let {
      it.isVisible = position == currentList.lastIndex || messageDay(row.time, zone) != messageDay(getItem(position + 1).time, zone)
      if (it.isVisible) {
        it.text = if (DateUtils.isToday(row.time)) { it.context.getString(R.string.chat_today) } else { dateFormat.format(instant) }
      }
    }
    val show = showMessageTime(row, currentList.getOrNull(position - 1), zone)
    val stamp = if (show || null != holder.receipt) { timeFormat.format(instant) } else { "" }
    holder.sender?.let { sender ->
      if (show && null != groupId) {
        val senderId = row.sender
        val card = cards[senderId]
        if (null != card) {
          presenter.previewProfile(card)
        }
        val cached = profiles[senderId]
        val photo = cached?.takeIf { null == card || it.data.revision >= card.revision }?.photo
        sender.bind(SenderAnchor(row.id, senderId), senderName(holder.itemView.context, senderId), photo) { anchor, avatar ->
          if (active && RecyclerView.NO_POSITION != holder.bindingAdapterPosition && holder.row?.id == anchor.message && holder.row?.sender == anchor.user) {
            finishSelection()
            onSender?.invoke(anchor, avatar)
          }
        }
      } else {
        sender.hide()
      }
    }
    holder.time.run {
      val summary = null != groupId && userId == row.sender && 0 < row.recipients
      isVisible = show || summary
      if (summary) {
        text = context.getString(R.string.group_read_count, stamp, row.readCount, row.recipients)
      } else if (show) {
        text = if (null != groupId && userId != row.sender) {
          context.getString(R.string.group_sender_stamp, senderName(context, row.sender), stamp)
        } else {
          stamp
        }
      }
    }
    holder.receipt?.run {
      val status = presenter.outbox.status(peer, row)
      val failed = SendStatus.FAILED == status
      if (failed && null == holder.retry) {
        val button = AppCompatImageButton(context, null, android.R.attr.borderlessButtonStyle).apply {
          this.setColorFilter(colors.error)
          this.setPadding(0, 0, 0, 0)
          this.setOnClickListener {
            holder.row?.let { current -> presenter.retryMessage(peer, current) }
          }
        }
        holder.retry = button
        (holder.bubble.parent as LinearLayout).addView(button, 0, LinearLayout.LayoutParams(48.dpi, 48.dpi))
      }
      holder.retry?.run {
        isVisible = failed
        if (failed) {
          val discard = presenter.outbox.find(peer, row)?.needsAttachment ?: false
          setImageResource(if (discard) { R.drawable.ic_bar_close } else { R.drawable.ic_chat_retry })
          contentDescription = context.getString(if (discard) { R.string.chat_dismiss_failed_upload } else { R.string.chat_retry_send })
        }
      }
      isVisible = !failed
      if (isVisible) {
        if (row.isImage) {
          if (null == background) {
            background = GradientDrawable().apply {
              this.setColor(0x99000000.toInt())
              this.cornerRadius = 12.dpf
            }
          }
          setPadding(6.dpi, 2.dpi, 6.dpi, 2.dpi)
        } else {
          background = null
          setPadding(0, 2.dpi, 0, 0)
        }
        when (status) {
          SendStatus.SENDING, SendStatus.ACCEPTED -> {
            val clock = drawable as? SendingClockDrawable ?: SendingClockDrawable()
              .also(::setImageDrawable)
            clock.accepted = SendStatus.ACCEPTED == status
          }
          SendStatus.DELIVERED, SendStatus.READ   -> setImageResource(R.drawable.ic_chat_read)
          else                                    -> setImageResource(R.drawable.ic_chat_sent)
        }
        setColorFilter(when {
          SendStatus.READ == status -> if (row.isImage) { 0xFF7ED9FF.toInt() } else { colors.actionIcon }
          row.isImage               -> Color.WHITE
          else                      -> colors.muted
        })
        val label = when (status) {
          SendStatus.SENDING   -> R.string.chat_sending
          SendStatus.ACCEPTED  -> R.string.chat_accepted
          SendStatus.DELIVERED -> R.string.chat_delivered
          SendStatus.READ      -> R.string.chat_read
          else                 -> R.string.chat_sent
        }
        contentDescription = context.getString(label, stamp)
      }
    }
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    bindStamp(holder, position, row)
    // A receipt only changes the stamp. Do not interrupt media playback or reset a thumbnail.
    if (holder.row?.id == row.id && holder.row?.messageIssue == row.messageIssue) {
      holder.row = row
      return
    }
    // The server replaces a local ID. Recreating selectable text here can move focus during an IME layout.
    val old = holder.row
    if (null != old && 0L > old.id && 0L < row.id && old.rowKey == row.rowKey &&
      !row.isImage && !row.isVideo && !row.isAudio && old.text == row.text && holder.message.isTextSelectable) {
      holder.row = row
      holder.bubble.isLongClickable = null != onMenu && null == groupId
      return
    }
    if (null != holder.row) {
      clear(holder)
    }
    if (row.isImage || row.isAudio || row.isVideo || row.isCall || 0 != row.messageIssue) {
      EmojiText.release(holder.message)
    }
    holder.run {
      this.row = row
      // After a restart the encrypted envelope has metadata but no local media file to open.
      val placeholder = presenter.outbox.find(peer, row)?.needsAttachment ?: false
      bubble.photoOverlay = !placeholder && row.isImage
      when {
        placeholder -> bubble.setPadding(12.dpi, 10.dpi, 12.dpi, 10.dpi)
        row.isImage -> bubble.setPadding(4.dpi, 4.dpi, 4.dpi, 4.dpi)
        row.isAudio -> bubble.setPadding(12.dpi, 2.dpi, 12.dpi, 2.dpi)
        else        -> bubble.setPadding(12.dpi, 10.dpi, 12.dpi, 10.dpi)
      }
      bubble.isLongClickable = null != onMenu && null == groupId && 0L < row.id
      photo.isLongClickable = bubble.isLongClickable
      photo.isFocusable = null != onPreview && (row.isImage || row.isVideo)
      val name = senderName(context, row.sender)
      val summary = row.summary(context)
      val description = context.getString(R.string.chat_sender, name, summary)
      message.run {
        isVisible = true
        setTextIsSelectable(!row.isImage && !row.isVideo && !row.isAudio && !row.isCall && 0 == row.messageIssue)
        isLongClickable = isTextSelectable || bubble.isLongClickable
        isFocusable = isTextSelectable || row.isAudio
        contentDescription = if (row.isImage || row.isVideo) { null } else { description }
        minimumHeight = if (isTextSelectable || row.isCall || 0 != row.messageIssue) { 28.dpi } else { 48.dpi }
        minimumWidth = if (isTextSelectable) { 24.dpi } else { 48.dpi }
        gravity = if (row.isImage) { Gravity.CENTER } else { Gravity.CENTER_VERTICAL }
        when {
          placeholder                -> {
            text = summary
            isFocusable = false
            contentDescription = description
          }
          row.isImage || row.isVideo -> {
            setText(R.string.media_loading)
            photo.run {
              isVisible = true
              contentDescription = description
              if (row.isVideo) {
                // The file descriptor carries no video dimensions. Reuse the decoded cover when possible.
                val cover = presenter.outbox.find(peer, row)?.media?.preview ?: presenter.cache.thumbnail(peer, row.id)
                sizeVideo(cover)
              } else {
                val scale = 260.dpf / maxOf(1, row.width, row.height)
                layoutParams = FrameLayout.LayoutParams(maxOf(80.dpi, (row.width * scale).toInt()), maxOf(64.dpi, (row.height * scale).toInt()))
              }
              bindPreview(row)
            }
          }
          row.isAudio                -> {
            val duration = context.audioTime(row.durationMs)
            bubble.voice(duration)
            contentDescription = context.getString(R.string.chat_sender, name, context.getString(R.string.voice_play, duration))
            setOnClickListener { playback.toggle(this, row.durationMs, holder.bubble) { presenter.download(row) } }
          }
          row.isCall                 -> {
            val icon = if (CallWire.VIDEO == row.callKind) { R.drawable.ic_chat_video } else { R.drawable.ic_call_phone }
            val drawable = requireNotNull(AppCompatResources.getDrawable(context, icon)).mutate()
            drawable.setTint(currentTextColor)
            drawable.setBounds(0, 0, 20.dpi, 20.dpi)
            compoundDrawablePadding = 8.dpi
            setCompoundDrawablesRelative(drawable, null, null, null)
            text = summary
          }
          0 != row.messageIssue      -> {
            text = summary
            if (ChatMessage.MISSING_KEY == row.messageIssue) {
              setTextColor(colors.actionText)
              isFocusable = true
              contentDescription = context.getString(R.string.sync_history)
              setOnClickListener { onRecover?.invoke() }
            }
          }
          else                       -> {
            val rendered = if (null != replies && BotMarkdown.isAnswer(peer, row.sender, row.text)) {
              replies.format(this, colors, row.text)
            } else {
              row.text
            }
            if (rendered !== row.text) {
              contentDescription = context.getString(R.string.chat_sender, name, rendered)
            }
            EmojiText.show(this, rendered)
          }
        }
      }
    }
    if (holder.itemView.isAttachedToWindow) {
      loadMedia(holder)
    }
  }

  private fun ImageView.sizeVideo(cover: Bitmap?) {
    val size = videoSize(cover?.width ?: 9, cover?.height ?: 16, 260.dpi, 260.dpi)
    if (size.width != layoutParams.width || size.height != layoutParams.height) {
      layoutParams = FrameLayout.LayoutParams(size.width, size.height)
    }
  }

  private fun View.bindPreview(row: ChatMessage) {
    setOnClickListener { onPreview?.invoke(row) }
    isClickable = null != onPreview
  }

  private fun loadMedia(holder: Holder) {
    val row = holder.row ?: return
    if (!active || null != holder.loading || null == submitted.message(row.id)) {
      return
    }
    if (0L > row.id) {
      val preview = presenter.outbox.find(peer, row)?.media?.preview ?: return
      holder.photo.setImageBitmap(preview)
      holder.message.isVisible = row.isVideo
      if (row.isVideo) {
        holder.message.setText(R.string.video_play)
      }
      holder.photo.bindPreview(row)
      return
    }
    if (row.isAudio && row.sizeBytes in 1L..2L * 1024 * 1024) {
      holder.loading = scope.launch {
        // Ignore rows that only cross the screen during a fling.
        delay(220.milliseconds)
        if (active && holder.itemView.isAttachedToWindow && holder.row?.id == row.id) {
          presenter.download(row, prefetch = true)
        }
      }
      return
    }
    if (!row.isImage && !row.isVideo) {
      return
    }
    holder.message.let {
      it.setOnClickListener(null)
      it.isFocusable = false
      it.isClickable = false
      it.setText(R.string.media_loading)
    }
    holder.loading = scope.launch {
      val bitmap = try {
        presenter.cache.thumbnail(peer, row.id) ?: run {
          val data = requireNotNull(presenter.download(row))
          withContext(Dispatchers.Default) {
            if (row.isVideo) { ChatAttachment.videoFrame(data) } else { ChatAttachment.decode(data, 640, row) }
          }.also {
            if (presenter.available(peer, row)) {
              presenter.cache.remember(peer, row, it)
            }
          }
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        null
      }
      if (active && holder.row?.id == row.id && null != submitted.message(row.id)) {
        // setImageBitmap(null) may keep an empty BitmapDrawable, masking a retry on reconnect.
        if (null == bitmap) {
          holder.photo.setImageDrawable(null)
        } else {
          if (row.isVideo) {
            holder.photo.sizeVideo(bitmap)
          }
          holder.photo.setImageBitmap(bitmap)
        }
        holder.message.let {
          it.isVisible = null == bitmap || row.isVideo
          if (null == bitmap) {
            it.isFocusable = true
            it.setText(R.string.media_retry)
            it.setOnClickListener {
              holder.loading = null
              loadMedia(holder)
            }
          } else if (row.isVideo) {
            it.isFocusable = true
            it.setText(R.string.video_play)
            it.bindPreview(row)
          }
        }
      }
    }
  }

  fun resume(list: RecyclerView) {
    active = true
    retryVisibleMedia(list)
  }

  fun pause(list: RecyclerView) {
    active = false
    finishSelection()
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      stopLoading(holder)
      holder.photo.setImageDrawable(null)
    }
  }

  fun show(list: RecyclerView, rows: List<ChatMessage>, committed: Runnable) {
    presenter.cache.retain { owner, id -> peer != owner || null != rows.message(id) }
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      val id = holder.row?.id ?: continue
      if (null == rows.message(id)) {
        stopLoading(holder)
      }
    }
    val previous = chronological
    val settled = previous == submitted
    submitted = rows
    if (settled && previous.size == rows.size + 1) {
      val removed = previous.indices.firstOrNull { previous[it] !== rows.getOrNull(it) }
      if (null != removed && (removed until rows.size).all { previous[it + 1] === rows[it] }) {
        removeItem(previous.lastIndex - removed, committed)
        return
      }
    }
    submitList(rows.asReversed(), committed)
  }

  override fun onCurrentListChanged(previousList: List<ChatMessage>, currentList: List<ChatMessage>) {
    super.onCurrentListChanged(previousList, currentList)
    // Inserts, paging and deletions can change the previous time footer and the next day header.
    var previous = previousList.lastIndex
    for (position in currentList.indices.reversed()) {
      val row = currentList[position]
      if (0L > row.id) {
        // Local rows have no ordering relationship to server IDs.
        previous = previousList.indexOfFirst { it.id == row.id }
      } else {
        while (0 <= previous && 0L < previousList[previous].id && previousList[previous].id < row.id) {
          --previous
        }
      }
      if (previousList.getOrNull(previous)?.id != row.id) {
        continue
      }
      if (previousList.getOrNull(previous - 1)?.id != currentList.getOrNull(position - 1)?.id ||
        previousList.getOrNull(previous + 1)?.id != currentList.getOrNull(position + 1)?.id) {
        notifyItemChanged(position)
      }
      --previous
    }
  }

  // Cached rows can be bound while the session is still offline. Retry only attached, failed previews.
  fun retryVisibleMedia(list: RecyclerView) {
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      val missing = holder.photo.isVisible && null == holder.photo.drawable
      if ((missing || (holder.row?.isAudio ?: false)) && (holder.loading?.isCompleted ?: true)) {
        holder.loading = null
        loadMedia(holder)
      }
    }
  }

  private fun clear(holder: Holder) {
    stopLoading(holder)
    holder.run {
      row = null
      bubble.clearVoice()
      photo.let {
        it.setImageDrawable(null)
        it.isVisible = false
        it.setOnClickListener(null)
      }
      message.let {
        it.setTextColor(normalTextColor)
        it.setTextIsSelectable(false)
        it.setCompoundDrawablesRelativeWithIntrinsicBounds(null, null, null, null)
        it.setOnClickListener(null)
        it.isClickable = false
      }
    }
  }

  override fun onViewAttachedToWindow(holder: Holder) = loadMedia(holder)

  private fun stopLoading(holder: Holder) {
    if (holder === selectedHolder) {
      finishSelection()
    }
    holder.photo.alpha = 1f
    playback.unbind(holder.message)
    if (holder.row?.isAudio ?: false) {
      holder.bubble.voiceIcon.jumpToCurrentState()
    }
    holder.loading?.cancel()
    holder.loading = null
  }

  override fun onViewDetachedFromWindow(holder: Holder) = stopLoading(holder)

  override fun onViewRecycled(holder: Holder) {
    EmojiText.release(holder.message)
    holder.message.text = null
    holder.message.contentDescription = null
    holder.photo.contentDescription = null
    holder.sender?.hide()
    clear(holder)
  }

  fun close() {
    onSender = null
    finishSelection()
    scope.cancel()
  }
}
