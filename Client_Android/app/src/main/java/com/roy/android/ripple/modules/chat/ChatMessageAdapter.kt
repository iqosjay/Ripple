package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.Bitmap
import android.graphics.drawable.GradientDrawable
import android.text.format.DateFormat
import android.util.LruCache
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Date

internal class ChatMessageAdapter(
  context: Context,
  private val presenter: ChatPresenter,
  private val playback: ChatPlayback,
  private val preview: (ChatMessage) -> Unit
) : BaseListAdapter<ChatMessage, ChatMessageAdapter.Holder>({ it.id }) {
  private val dateFormat = DateFormat.getMediumDateFormat(context)
  private val timeFormat = DateFormat.getTimeFormat(context)
  private val scope = MainScope()
  private val thumbnails = object : LruCache<Long, Bitmap>(8 * 1024 * 1024) {
    override fun sizeOf(key: Long, value: Bitmap) = value.allocationByteCount
  }
  var userId = 0

  class Holder(
    root: LinearLayout,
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
    val colors = context.palette()
    val ink = colors.text
    val muted = MaterialColors.compositeARGBWithAlpha(ink, 175)
    val date = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTextColor(muted)
      this.gravity = Gravity.CENTER
      this.setPadding(0, context.dp(12), 0, context.dp(12))
    }
    val photo = ImageView(context).apply {
      this.isVisible = false
      this.scaleType = ImageView.ScaleType.CENTER_CROP
      this.background = GradientDrawable().apply {
        this.setColor(MaterialColors.layer(colors.surface, colors.action, 0.10f))
        this.cornerRadius = context.dp(8).toFloat()
      }
      this.clipToOutline = true
    }
    val message = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(ink)
      this.maxWidth = context.dp(440)
    }
    val stamp = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTextColor(muted)
      this.setPadding(0, context.dp(2), 0, 0)
    }
    val bubble = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.elevation = context.resources.displayMetrics.density
      this.background = GradientDrawable().apply {
        this.setColor(if (mine) { MaterialColors.layer(colors.surface, colors.action, 0.14f) } else { colors.surface })
        val radius = context.dp(16).toFloat()
        val tail = context.dp(4).toFloat()
        val right = mine == (View.LAYOUT_DIRECTION_LTR == parent.layoutDirection)
        val leftRadius = if (right) { radius } else { tail }
        val rightRadius = if (right) { tail } else { radius }
        this.cornerRadii = floatArrayOf(radius, radius, radius, radius, rightRadius, rightRadius, leftRadius, leftRadius)
      }
      this.setPadding(context.dp(12), context.dp(8), context.dp(12), context.dp(6))
      this.addView(photo, WRAP_CONTENT, WRAP_CONTENT)
      this.addView(message, WRAP_CONTENT, WRAP_CONTENT)
      this.addView(stamp, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.END
      })
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(0, context.dp(3), 0, context.dp(3))
      this.addView(date, MATCH_PARENT, WRAP_CONTENT)
      this.addView(bubble, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = if (mine) { Gravity.END } else { Gravity.START }
        this.marginStart = context.dp(if (mine) { 60 } else { 12 })
        this.marginEnd = context.dp(if (mine) { 12 } else { 60 })
      })
    }
    return Holder(root, date, photo, message, stamp)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    val instant = Date(row.time)
    val day = dateFormat.format(instant)
    clear(holder)
    if (row.isImage || row.isAudio || row.isVideo) {
      EmojiText.release(holder.message)
    }
    holder.run {
      this.row = row
      date.let {
        it.isVisible = 0 == position || day != dateFormat.format(Date(getItem(position - 1).time))
        it.text = day
      }
      val description = context.getString(R.string.chat_sender, context.getString(demoName(row.sender)), row.summary(context))
      message.run {
        isVisible = true
        contentDescription = description
        setTextIsSelectable(!row.isImage && !row.isAudio && !row.isVideo)
        minimumHeight = if (row.isAudio) { context.dp(44) } else { 0 }
        gravity = Gravity.CENTER_VERTICAL
        when {
          row.isImage || row.isVideo -> {
            setText(R.string.media_loading)
            photo.run {
              isVisible = true
              contentDescription = description
              val size = context.dp(232)
              (background as GradientDrawable).cornerRadius = if (row.isVideo) { size / 2f } else { context.dp(8).toFloat() }
              val scale = size.toFloat() / maxOf(1, row.width, row.height)
              layoutParams = LinearLayout.LayoutParams(
                if (row.isVideo) { size } else { maxOf(context.dp(80), (row.width * scale).toInt()) },
                if (row.isVideo) { size } else { maxOf(context.dp(64), (row.height * scale).toInt()) }
              )
              setOnClickListener { preview(row) }
            }
          }
          row.isAudio                -> {
            text = context.getString(R.string.media_play, audioTime(row.durationMs))
            setOnClickListener { playback.toggle(this, row.durationMs) { presenter.download(row) } }
          }
          else                       -> EmojiText.show(this, row.text)
        }
      }
      time.text = timeFormat.format(instant)
    }
    if (holder.itemView.isAttachedToWindow) {
      loadImage(holder)
    }
  }

  private fun loadImage(holder: Holder) {
    val row = holder.row ?: return
    if ((!row.isImage && !row.isVideo) || null != holder.loading) {
      return
    }
    holder.message.let {
      it.setOnClickListener(null)
      it.setText(R.string.media_loading)
    }
    holder.loading = scope.launch {
      val bitmap = try {
        thumbnails.get(row.id) ?: run {
          val data = requireNotNull(presenter.download(row))
          withContext(Dispatchers.Default) {
            if (row.isVideo) { ChatAttachment.videoFrame(data) } else { ChatAttachment.decode(data, 640, row) }
          }.also { thumbnails.put(row.id, it) }
        }
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        null
      }
      if (holder.row === row) {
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

  // Cached rows can be bound while the session is still offline. Retry only attached, failed previews.
  fun retryVisibleMedia(list: RecyclerView) {
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? Holder ?: continue
      if (holder.photo.isVisible && null == holder.photo.drawable && (holder.loading?.isCompleted ?: false)) {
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
        it.setOnClickListener(null)
        it.isClickable = false
      }
    }
  }

  override fun onViewAttachedToWindow(holder: Holder) = loadImage(holder)

  private fun stopLoading(holder: Holder) {
    playback.unbind(holder.message)
    holder.loading?.cancel()
    holder.loading = null
  }

  override fun onViewDetachedFromWindow(holder: Holder) = stopLoading(holder)

  override fun onViewRecycled(holder: Holder) {
    EmojiText.release(holder.message)
    clear(holder)
  }

  fun close() {
    scope.cancel()
    thumbnails.evictAll()
  }
}
