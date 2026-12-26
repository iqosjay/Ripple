package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.view.ActionMode
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class ChatMessageAdapter(
  context: Context,
  private val presenter: ChatPresenter,
  private val playback: ChatPlayback,
  private val groupId: Int?,
  chatId: Int,
  private val preview: (ChatMessage) -> Unit,
  private val menu: (View, ChatMessage, Boolean) -> Unit
) : BaseListAdapter<ChatMessage, ChatMessageAdapter.Holder>({ it.id }) {
  private val colors = context.palette()
  private val dateFormat = DateFormat.getMediumDateFormat(context)
  private val timeFormat = DateFormat.getTimeFormat(context)
  private val scope = MainScope()
  private var active = false
  private var selection: ActionMode? = null
  private var selectedHolder: Holder? = null
  private var submitted = emptyList<ChatMessage>()
  private val thumbnails get() = presenter.thumbnails
  private val peer = groupId?.let { -it } ?: chatId
  var userId = 0

  class Holder(
    root: LinearLayout,
    val bubble: ChatBubble,
    val date: TextView,
    val photo: ImageView,
    val message: TextView,
    val time: TextView
  ) : RecyclerView.ViewHolder(root) {
    var row: ChatMessage? = null
    var loading: Job? = null
  }

  override fun getItemViewType(position: Int) = if (userId == getItem(position).sender) { 1 } else { 0 }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val mine = 1 == viewType
    val colors = this.colors
    val ink = colors.text
    val muted = MaterialColors.compositeARGBWithAlpha(ink, 175)
    val date = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTextColor(muted)
      this.gravity = Gravity.CENTER
      this.setPadding(0, 12.dpi, 0, 12.dpi)
    }
    val photo = ImageView(context).apply {
      this.isVisible = false
      this.scaleType = ImageView.ScaleType.CENTER_CROP
      this.background = GradientDrawable().apply {
        this.setColor(MaterialColors.layer(colors.surface, colors.action, 0.10f))
        this.cornerRadius = 8.dpf
      }
      this.clipToOutline = true
    }
    val message = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(ink)
      this.maxWidth = 440.dpi
    }
    val stamp = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTextColor(muted)
      this.textSize = 11f
      this.includeFontPadding = false
      this.setSingleLine()
      this.ellipsize = TextUtils.TruncateAt.START
      this.compoundDrawablePadding = 4.dpi
    }
    val bubble = ChatBubble(context).apply {
      this.elevation = context.resources.displayMetrics.density
      this.background = GradientDrawable().apply {
        this.setColor(if (mine) { colors.outgoingBubble } else { colors.surface })
        val radius = 13.dpf
        val tail = 4.dpf
        val right = mine == (View.LAYOUT_DIRECTION_LTR == parent.layoutDirection)
        val leftRadius = if (right) { radius } else { tail }
        val rightRadius = if (right) { tail } else { radius }
        this.cornerRadii = floatArrayOf(radius, radius, radius, radius, rightRadius, rightRadius, leftRadius, leftRadius)
      }
      this.content(photo, message, stamp)
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.orientation = LinearLayout.VERTICAL
      this.addView(date, MATCH_PARENT, WRAP_CONTENT)
      this.addView(bubble, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = if (mine) { Gravity.END } else { Gravity.START }
        // Row padding clips the elevation shadow. Margins keep it inside the drawable area.
        this.topMargin = 6.dpi
        this.bottomMargin = 6.dpi
        this.marginStart = if (mine) { 60.dpi } else { 12.dpi }
        this.marginEnd = if (mine) { 12.dpi } else { 60.dpi }
      })
    }
    val holder = Holder(root, bubble, date, photo, message, stamp)
    val longPress = View.OnLongClickListener {
      if (null != groupId) {
        return@OnLongClickListener false
      }
      val row = holder.row ?: return@OnLongClickListener false
      finishSelection()
      menu(bubble, row, false)
      true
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
      if (null == groupId) {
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
        menu(holder.bubble, row, true)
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

  private var roster = emptyMap<Int, String>()

  fun members(names: Map<Int, String>) {
    if (names != roster) {
      roster = names
      if (0 < itemCount) {
        notifyItemRangeChanged(0, itemCount)
      }
    }
  }

  private fun senderName(context: Context, id: Int): String {
    if (null != groupId) {
      return roster[id]?.takeIf { it.isNotBlank() } ?: id.toString()
    }
    return presenter.profile(id)?.name ?: presenter.contacts.friend(id)?.nickname ?: context.getString(R.string.profile_name_unavailable)
  }

  private fun bindStamp(holder: Holder, position: Int, row: ChatMessage) {
    val instant = Date(row.time)
    val day = dateFormat.format(instant)
    holder.date.let {
      it.isVisible = 0 == position || day != dateFormat.format(Date(getItem(position - 1).time))
      it.text = if (DateUtils.isToday(row.time)) { it.context.getString(R.string.chat_today) } else { day }
    }
    holder.time.run {
      if (row.isImage) {
        setTextColor(Color.WHITE)
        if (null == background) {
          background = GradientDrawable().apply {
            this.setColor(0x99000000.toInt())
            this.cornerRadius = 9.dpf
          }
        }
        setPadding(6.dpi, 2.dpi, 6.dpi, 2.dpi)
      } else {
        background = null
        setTextColor(colors.muted)
        setPadding(0, 2.dpi, 0, 0)
      }
      val stamp = timeFormat.format(instant)
      text = if (null != groupId && userId != row.sender) {
        context.getString(R.string.group_sender_stamp, senderName(context, row.sender), stamp)
      } else {
        stamp
      }
      if (null == groupId && userId == row.sender) {
        val icon = if (row.isRead) { R.drawable.ic_chat_read } else { R.drawable.ic_chat_sent }
        val tick = AppCompatResources.getDrawable(context, icon)?.mutate()
        tick?.setTint(when {
          row.isImage -> Color.WHITE
          row.isRead  -> colors.actionIcon
          else        -> colors.muted
        })
        setCompoundDrawablesRelativeWithIntrinsicBounds(null, null, tick, null)
        contentDescription = context.getString(if (row.isRead) { R.string.chat_read } else { R.string.chat_sent }, stamp)
      }
    }
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    bindStamp(holder, position, row)
    // A receipt only changes the stamp. Do not interrupt media playback or reset a thumbnail.
    if (holder.row?.id == row.id) {
      holder.row = row
      return
    }
    clear(holder)
    if (row.isImage || row.isAudio || row.isVideo) {
      EmojiText.release(holder.message)
    }
    holder.run {
      this.row = row
      when {
        row.isImage -> bubble.setPadding(4.dpi, 4.dpi, 4.dpi, 4.dpi)
        row.isAudio -> bubble.setPadding(12.dpi, 6.dpi, 12.dpi, 6.dpi)
        else        -> bubble.setPadding(12.dpi, 10.dpi, 12.dpi, 10.dpi)
      }
      val name = senderName(context, row.sender)
      val description = context.getString(R.string.chat_sender, name, row.summary(context))
      message.run {
        isVisible = true
        setTextIsSelectable(!row.isImage && !row.isVideo && !row.isAudio)
        isLongClickable = true
        contentDescription = description
        minimumHeight = if (row.isAudio) { 44.dpi } else { 0 }
        gravity = Gravity.CENTER_VERTICAL
        when {
          row.isImage || row.isVideo -> {
            setText(R.string.media_loading)
            photo.run {
              isVisible = true
              contentDescription = description
              val size = if (row.isVideo) { 232.dpi } else { 260.dpi }
              (background as GradientDrawable).cornerRadius = if (row.isVideo) { size / 2f } else { 8.dpf }
              val scale = size.toFloat() / maxOf(1, row.width, row.height)
              layoutParams = FrameLayout.LayoutParams(
                if (row.isVideo) { size } else { maxOf(80.dpi, (row.width * scale).toInt()) },
                if (row.isVideo) { size } else { maxOf(64.dpi, (row.height * scale).toInt()) }
              )
              setOnClickListener { preview(row) }
            }
          }
          row.isAudio                -> {
            val wave = AppCompatResources.getDrawable(context, R.drawable.ic_voice_wave)?.mutate()
            wave?.setTint(colors.muted)
            setCompoundDrawablesRelativeWithIntrinsicBounds(null, null, wave, null)
            compoundDrawablePadding = 10.dpi
            text = context.getString(R.string.media_play, audioTime(row.durationMs))
            setOnClickListener { playback.toggle(this, row.durationMs) { presenter.download(row) } }
          }
          else                       -> EmojiText.show(this, row.text)
        }
      }
    }
    if (holder.itemView.isAttachedToWindow) {
      loadImage(holder)
    }
  }

  private fun loadImage(holder: Holder) {
    val row = holder.row ?: return
    if (!active || (!row.isImage && !row.isVideo) || null != holder.loading || null == submitted.message(row.id)) {
      return
    }
    holder.message.let {
      it.setOnClickListener(null)
      it.setText(R.string.media_loading)
    }
    holder.loading = scope.launch {
      val bitmap = try {
        thumbnails.get(peer to row.id) ?: run {
          val data = requireNotNull(presenter.download(row))
          withContext(Dispatchers.Default) {
            if (row.isVideo) { ChatAttachment.videoFrame(data) } else { ChatAttachment.decode(data, 640, row) }
          }.also { thumbnails.put(peer to row.id, it) }
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        null
      }
      if (active && holder.row?.id == row.id && null != submitted.message(row.id)) {
        holder.photo.setImageBitmap(bitmap)
        holder.message.let {
          it.isVisible = null == bitmap || row.isVideo
          if (null == bitmap) {
            it.setText(R.string.media_retry)
            it.setOnClickListener {
              holder.loading = null
              loadImage(holder)
            }
          } else if (row.isVideo) {
            it.setText(R.string.video_play)
            it.setOnClickListener { preview(row) }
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
    for (key in thumbnails.snapshot().keys) {
      if (peer == key.first && null == rows.message(key.second)) {
        thumbnails.remove(key)
      }
    }
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      val id = holder.row?.id ?: continue
      if (null == rows.message(id)) {
        stopLoading(holder)
      }
    }
    val previous = currentList
    val settled = previous == submitted
    submitted = rows
    if (settled && previous.size == rows.size + 1) {
      val removed = previous.indices.firstOrNull { previous[it] !== rows.getOrNull(it) }
      if (null != removed && (removed until rows.size).all { previous[it + 1] === rows[it] }) {
        removeItem(removed)
        committed.run()
        return
      }
    }
    submitList(rows, committed)
  }

  override fun onCurrentListChanged(previousList: List<ChatMessage>, currentList: List<ChatMessage>) {
    super.onCurrentListChanged(previousList, currentList)
    // Deleting the first message of a day moves its date header onto an otherwise unchanged row.
    var previous = 0
    for ((position, row) in currentList.withIndex()) {
      val start = previous
      while (previous < previousList.size && previousList[previous].id < row.id) {
        ++previous
      }
      if (previous < previousList.size && previousList[previous].id == row.id) {
        if (start != previous || (0 < position && (0 == previous || currentList[position - 1].id != previousList[previous - 1].id))) {
          notifyItemChanged(position)
        }
        ++previous
      }
    }
  }

  // Cached rows can be bound while the session is still offline. Retry only attached, failed previews.
  fun retryVisibleMedia(list: RecyclerView) {
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      if (holder.photo.isVisible && null == holder.photo.drawable && (holder.loading?.isCompleted ?: true)) {
        holder.loading = null
        loadImage(holder)
      }
    }
  }

  private fun clear(holder: Holder) {
    stopLoading(holder)
    holder.run {
      row = null
      photo.let {
        it.setImageDrawable(null)
        it.isVisible = false
        it.setOnClickListener(null)
      }
      message.let {
        it.setTextIsSelectable(false)
        it.setCompoundDrawablesRelativeWithIntrinsicBounds(null, null, null, null)
        it.setOnClickListener(null)
        it.isClickable = false
      }
    }
  }

  override fun onViewAttachedToWindow(holder: Holder) = loadImage(holder)

  private fun stopLoading(holder: Holder) {
    if (holder === selectedHolder) {
      finishSelection()
    }
    holder.photo.alpha = 1f
    playback.unbind(holder.message)
    holder.loading?.cancel()
    holder.loading = null
  }

  override fun onViewDetachedFromWindow(holder: Holder) = stopLoading(holder)

  override fun onViewRecycled(holder: Holder) {
    EmojiText.release(holder.message)
    holder.message.text = null
    holder.message.contentDescription = null
    holder.photo.contentDescription = null
    clear(holder)
  }

  fun close() {
    finishSelection()
    scope.cancel()
  }
}
