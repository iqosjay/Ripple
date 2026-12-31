package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.SpannableString
import android.text.Spanned
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.text.style.ForegroundColorSpan
import android.text.style.ReplacementSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.chat.message.SendStatus
import com.roy.android.ripple.modules.chat.message.summary
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.RipplePalette
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import java.util.Date
import kotlin.math.roundToInt

internal data class DialogSummary(
  val userId: Int,
  val peerId: Int,
  val last: ChatMessage?,
  val draft: String,
  val unread: Int,
  val profile: UserProfile?,
  val groupName: String? = null,
  val contact: ContactReply.Contact? = null,
  val groupPhoto: Bitmap? = null,
  val canAdd: Boolean = false,
  val photoDraft: Boolean = false,
  val pinned: Boolean = false,
  val muted: Boolean = false,
  val selected: Boolean = false,
  val opened: Boolean = false,
  val query: String? = null,
  val local: ChatMessage? = null,
  val delivery: SendStatus? = null
) {
  // A group and a user may have the same public number.
  val key get() = if (null == groupName) { peerId } else { -peerId }
}

internal class DialogListAdapter(private val contacts: Boolean) :
  BaseListAdapter<DialogSummary, DialogListAdapter.Holder>({ if (null == it.query) { it.key } else { it.key to it.last?.id } }) {
  var onPreviewProfile: ((RippleClient.Profile) -> Unit)? = null
  var onAddContact: ((Int) -> Unit)? = null
    set(value) {
      val old = field
      field = value
      refreshActions(old, value)
    }
  var onSelect: ((DialogSummary) -> Unit)? = null
    set(value) {
      val old = field
      field = value
      refreshActions(old, value)
    }
  var onOpen: ((DialogSummary, AvatarView) -> Unit)? = null
    set(value) {
      val old = field
      field = value
      refreshActions(old, value)
    }

  // Existing holders only need rebinding when the set of available actions changes.
  private fun refreshActions(old: Function<*>?, current: Function<*>?) {
    if (0 < itemCount && (null == old) != (null == current)) {
      notifyItemRangeChanged(0, itemCount)
    }
  }

  // The private list RPC uses a framed-picture marker for an image. Never replace emoji inside user text.
  private class PhotoIcon(context: Context, color: Int) : ReplacementSpan() {
    private val icon = checkNotNull(AppCompatResources.getDrawable(context, R.drawable.ic_scanner_gallery)).mutate().apply {
      this.setTint(color)
    }

    override fun getSize(paint: Paint, text: CharSequence, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int {
      if (null != fm) {
        paint.getFontMetricsInt(fm)
      }
      return (paint.descent() - paint.ascent()).roundToInt()
    }

    override fun draw(canvas: Canvas, text: CharSequence, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
      val side = getSize(paint, text, start, end, null)
      val left = x.roundToInt()
      val edge = (y + paint.ascent()).roundToInt()
      icon.setBounds(left, edge, left + side, edge + side)
      icon.draw(canvas)
    }
  }

  class Divider(colors: RipplePalette) : RecyclerView.ItemDecoration() {
    private val line = Paint().apply { this.color = colors.outlineVariant }

    override fun onDrawOver(canvas: Canvas, parent: RecyclerView, state: RecyclerView.State) {
      val start = 80.dpf
      val end = parent.width - 16.dpf
      val rtl = android.view.View.LAYOUT_DIRECTION_RTL == parent.layoutDirection
      for (index in 0 until parent.childCount) {
        val row = parent.getChildAt(index)
        val y = row.y + row.height - 1f
        canvas.drawLine(if (rtl) { 16.dpf } else { start }, y, if (rtl) { parent.width - start } else { end }, y, line)
      }
    }
  }

  class Holder(
    root: LinearLayout,
    val avatar: AvatarView,
    val tick: ImageView,
    val pin: ImageView,
    val mute: ImageView,
    val name: TextView,
    val time: TextView,
    val summary: TextView,
    val badge: TextView,
    val add: ImageButton?
  ) : RecyclerView.ViewHolder(root)

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val avatar = AvatarView(context)
    val name = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium)
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val time = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodySmall)
      this.setPaddingRelative(8.dpi, 0, 0, 0)
    }
    fun indicator(icon: Int, description: Int) = ImageView(context).apply {
      this.setImageResource(icon)
      this.setColorFilter(context.palette().muted)
      this.contentDescription = context.getString(description)
    }
    val mute = indicator(R.drawable.ic_dialog_mute, R.string.dialogs_mute)
    val pin = indicator(R.drawable.ic_dialog_pin, R.string.dialogs_pin)
    val header = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(name, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(mute, 16.dpi, 16.dpi)
      this.addView(pin, 16.dpi, 16.dpi)
      this.addView(time, WRAP_CONTENT, WRAP_CONTENT)
    }
    val summary = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setPadding(0, 4.dpi, 0, 0)
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val badge = TextView(context).apply {
      val fill = context.palette().actionIcon
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_LabelSmall)
      this.setTextColor(RipplePalette.onSwatch(fill))
      this.gravity = Gravity.CENTER
      this.minWidth = 20.dpi
      this.minHeight = 20.dpi
      this.setPadding(6.dpi, 0, 6.dpi, 0)
      this.background = GradientDrawable().apply {
        this.setColor(fill)
        this.cornerRadius = 24.dpf
      }
    }
    val preview = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(summary, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(badge, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.marginStart = 8.dpi
      })
    }
    val details = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPaddingRelative(16.dpi, 0, 0, 0)
      this.addView(header, MATCH_PARENT, WRAP_CONTENT)
      this.addView(preview, MATCH_PARENT, WRAP_CONTENT)
    }
    val colors = context.palette()
    val tick = ImageView(context).apply {
      this.isVisible = false
      this.setImageResource(R.drawable.ic_theme_check)
      this.setColorFilter(colors.onAction)
      this.setPadding(4.dpi, 4.dpi, 4.dpi, 4.dpi)
      this.background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(colors.action)
        this.setStroke(2.dpi, colors.surface)
      }
    }
    val portrait = FrameLayout(context).apply {
      this.addView(avatar, 48.dpi, 48.dpi)
      this.addView(tick, FrameLayout.LayoutParams(21.dpi, 21.dpi, Gravity.BOTTOM or Gravity.END))
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 12.dpi)
      val ripple = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)
      this.foreground = AppCompatResources.getDrawable(context, ripple.resourceId)
      this.addView(portrait, 48.dpi, 48.dpi)
      this.addView(details, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    val add = if (contacts) {
      val colors = context.palette()
      ImageButton(context).apply {
        this.scaleType = ImageView.ScaleType.CENTER
        this.setPadding(0, 0, 0, 0)
        this.setImageResource(R.drawable.ic_contact_new)
        this.setColorFilter(colors.onAction)
        val circle = GradientDrawable().apply {
          this.shape = GradientDrawable.OVAL
          this.setColor(colors.action)
        }
        this.background = RippleDrawable(ColorStateList.valueOf(0x44FFFFFF), circle, null)
        root.addView(this, LinearLayout.LayoutParams(48.dpi, 48.dpi).apply { this.marginStart = 8.dpi })
      }
    } else {
      null
    }
    val holder = Holder(root, avatar, tick, pin, mute, name, time, summary, badge, add)
    root.setOnLongClickListener {
      val select = onSelect ?: return@setOnLongClickListener false
      val row = currentList.getOrNull(holder.bindingAdapterPosition) ?: return@setOnLongClickListener false
      if (0 == row.key) {
        return@setOnLongClickListener false
      }
      select(row)
      true
    }
    add?.setOnClickListener {
      currentList.getOrNull(holder.bindingAdapterPosition)?.takeIf { it.canAdd }?.let { onAddContact?.invoke(it.peerId) }
    }
    root.setOnClickListener { currentList.getOrNull(holder.bindingAdapterPosition)?.let { onOpen?.invoke(it, holder.avatar) } }
    return holder
  }

  override fun onViewRecycled(holder: Holder) = EmojiText.release(holder.summary)

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    holder.itemView.isLongClickable = null != onSelect && 0 != row.key && null == row.query
    holder.itemView.isClickable = null != onOpen
    val peer = row.groupName ?: row.contact?.nickname ?: row.profile?.name ?: context.getString(R.string.profile_name_unavailable)
    row.contact?.profile?.let { onPreviewProfile?.invoke(it) }
    // Local preview IDs are never used as history anchors or delete cutoffs.
    val last = row.local ?: row.last
    holder.run {
      avatar.bind(row.key, peer, row.groupPhoto ?: row.profile?.photo)
      val colors = context.palette()
      if (0 == row.key) {
        avatar.text = null
        avatar.background = GradientDrawable().apply {
          this.shape = GradientDrawable.OVAL
          this.setColor(colors.secondaryContainer)
        }
        val icon = requireNotNull(AppCompatResources.getDrawable(context, R.drawable.ic_dialog_archive)).mutate()
        icon.setTint(colors.onSecondaryContainer)
        avatar.foreground = android.graphics.drawable.InsetDrawable(icon, 12.dpi)
      } else {
        avatar.foreground = null
      }
      tick.isVisible = row.selected
      pin.isVisible = row.pinned
      mute.isVisible = row.muted
      itemView.isSelected = row.selected || row.opened
      itemView.setBackgroundColor(when {
        row.selected -> colors.secondaryContainer
        row.opened   -> colors.containerHigh
        else         -> colors.surface
      })
      name.text = peer
      add?.let {
        it.isVisible = null != onAddContact && row.canAdd
        it.contentDescription = context.getString(R.string.contact_add_person, peer)
      }
      time.isVisible = null != last
      if (null != last) {
        val format = if (DateUtils.isToday(last.time)) {
          DateFormat.getTimeFormat(context)
        } else {
          DateFormat.getDateFormat(context)
        }
        time.text = format.format(Date(last.time))
      }
      name.setTextColor(if (itemView.isSelected) { colors.onSecondaryContainer } else { colors.text })
      time.setTextColor(if (!row.muted && 0 < row.unread) { colors.actionText } else { colors.muted })
      badge.let {
        it.isVisible = 0 < row.unread
        val fill = if (row.muted) { colors.muted } else { colors.actionIcon }
        (it.background as GradientDrawable).setColor(fill)
        it.setTextColor(RipplePalette.onSwatch(fill))
        it.text = if (99 < row.unread) { context.getString(R.string.chat_unread_limit) } else { row.unread.toString() }
        it.contentDescription = context.resources.getQuantityString(R.plurals.chat_unread, row.unread, row.unread)
      }
      summary.let {
        val query = row.query
        if (null != query && null != last) {
          it.setTextColor(colors.muted)
          val position = last.text.indexOf(query, ignoreCase = true).coerceAtLeast(0)
          var start = (position - 12).coerceAtLeast(0)
          if (0 < start && last.text[start].isLowSurrogate()) {
            --start
          }
          val prefix = if (0 < start) { context.getString(R.string.search_ellipsis) } else { "" }
          val preview = SpannableString(prefix + last.text.substring(start).replace('\n', ' '))
          val offset = prefix.length + position - start
          preview.setSpan(ForegroundColorSpan(colors.primary), offset, offset + query.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
          EmojiText.show(it, preview)
          return@let
        }
        val contact = row.contact
        val draft = 0 != row.key && !contacts && !(contact?.pending ?: false) && row.draft.isNotBlank()
        it.setTextColor(when {
          draft                             -> colors.actionText
          SendStatus.FAILED == row.delivery -> colors.error
          else                              -> colors.muted
        })
        val photo = if (draft) {
          row.photoDraft
        } else {
          !contacts && null != last && (last.isImage || "\uD83D\uDDBC\uFE0F" == last.text)
        }
        val token = if (photo) { context.getString(R.string.chat_draft_photo) } else { null }
        val text = when {
          0 == row.key                          -> row.draft
          null != contact && contact.pending    -> context.getString(if (contact.incoming) { R.string.contact_incoming } else { R.string.contact_waiting })
          contacts                              -> (contact?.profile ?: row.profile?.data)?.bio.orEmpty().ifBlank { context.getString(R.string.profile_bio_empty) }
          draft                                 -> context.getString(R.string.chat_draft, row.draft)
          null != row.groupName && null == last -> context.getString(R.string.public_id, row.peerId.toString())
          null == last                          -> context.getString(R.string.chat_no_messages)
          SendStatus.SENDING == row.delivery    -> context.getString(R.string.chat_preview_sending, token ?: last.summary(context))
          SendStatus.ACCEPTED == row.delivery   -> context.getString(R.string.chat_preview_accepted, token ?: last.summary(context))
          SendStatus.FAILED == row.delivery     -> context.getString(R.string.chat_preview_failed, token ?: last.summary(context))
          row.userId == last.sender             -> context.getString(R.string.chat_outgoing, token ?: last.summary(context))
          else                                  -> token ?: last.summary(context)
        }
        val start = if (null != token) { text.indexOf(token) } else { -1 }
        val preview = if (0 <= start && null != token) {
          SpannableString(text).apply {
            this.setSpan(PhotoIcon(context, it.currentTextColor), start, start + token.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
          }
        } else {
          text
        }
        EmojiText.show(it, preview)
      }
    }
  }
}
