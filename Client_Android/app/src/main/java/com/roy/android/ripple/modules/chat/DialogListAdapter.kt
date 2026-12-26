package com.roy.android.ripple.modules.chat

import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.graphics.ColorUtils
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.RipplePalette
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView
import java.util.Date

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
  val canAdd: Boolean = false
) {
  // A group and a user may have the same public number.
  val key get() = if (null == groupName) { peerId } else { -peerId }
}

internal class DialogListAdapter(
  private val previewProfile: (com.roy.android.ripple.core.RippleClient.Profile) -> Unit,
  private val contacts: Boolean = false,
  private val addContact: ((Int) -> Unit)? = null,
  private val openChat: (DialogSummary) -> Unit
) :
  BaseListAdapter<DialogSummary, DialogListAdapter.Holder>({ it.key }) {

  class Divider(colors: RipplePalette) : RecyclerView.ItemDecoration() {
    private val line = Paint().apply { this.color = ColorUtils.setAlphaComponent(colors.text, 26) }

    override fun onDrawOver(canvas: Canvas, parent: RecyclerView, state: RecyclerView.State) {
      val start = 76.dpf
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
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Subtitle1)
      this.setTypeface(Typeface.DEFAULT, Typeface.BOLD)
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val time = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setPaddingRelative(8.dpi, 0, 0, 0)
    }
    val header = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(name, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(time, WRAP_CONTENT, WRAP_CONTENT)
    }
    val summary = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
      this.setPadding(0, 3.dpi, 0, 0)
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val badge = TextView(context).apply {
      val fill = context.palette().actionIcon
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTypeface(Typeface.DEFAULT, Typeface.BOLD)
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
      this.setPaddingRelative(12.dpi, 0, 0, 0)
      this.addView(header, MATCH_PARENT, WRAP_CONTENT)
      this.addView(preview, MATCH_PARENT, WRAP_CONTENT)
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 12.dpi)
      val ripple = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)
      this.setBackgroundResource(ripple.resourceId)
      this.addView(avatar, 48.dpi, 48.dpi)
      this.addView(details, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    val add = addContact?.let {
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
    }
    val holder = Holder(root, avatar, name, time, summary, badge, add)
    add?.setOnClickListener {
      currentList.getOrNull(holder.bindingAdapterPosition)?.takeIf { it.canAdd }?.let { addContact?.invoke(it.peerId) }
    }
    root.setOnClickListener { currentList.getOrNull(holder.bindingAdapterPosition)?.let(openChat) }
    return holder
  }

  override fun onViewRecycled(holder: Holder) = EmojiText.release(holder.summary)

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    val peer = row.groupName ?: row.contact?.nickname ?: row.profile?.name ?: context.getString(R.string.profile_name_unavailable)
    row.contact?.profile?.let(previewProfile)
    val last = row.last
    holder.run {
      avatar.bind(row.key, peer, row.groupPhoto ?: row.profile?.photo)
      name.text = peer
      add?.let {
        it.isVisible = row.canAdd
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
      val colors = context.palette()
      name.setTextColor(colors.text)
      time.setTextColor(if (0 < row.unread) { colors.actionText } else { colors.muted })
      badge.let {
        it.isVisible = 0 < row.unread
        it.text = if (99 < row.unread) { context.getString(R.string.chat_unread_limit) } else { row.unread.toString() }
        it.contentDescription = context.resources.getQuantityString(R.plurals.chat_unread, row.unread, row.unread)
      }
      summary.let {
        it.setTextColor(colors.muted)
        val contact = row.contact
        val text = when {
          null != contact && contact.pending    -> context.getString(if (contact.incoming) { R.string.contact_incoming } else { R.string.contact_waiting })
          contacts                              -> context.getString(R.string.drawer_user_id, row.peerId.toString())
          row.draft.isNotBlank()                -> context.getString(R.string.chat_draft, row.draft)
          null != row.groupName && null == last -> context.getString(R.string.group_id, row.peerId.toString())
          null == last                          -> context.getString(R.string.chat_no_messages)
          row.userId == last.sender             -> context.getString(R.string.chat_outgoing, last.summary(context))
          else                                  -> last.summary(context)
        }
        EmojiText.show(it, text)
      }
    }
  }
}
