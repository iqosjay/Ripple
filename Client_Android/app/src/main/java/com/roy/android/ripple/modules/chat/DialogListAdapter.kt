package com.roy.android.ripple.modules.chat

import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.chat.emoji.EmojiText
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.RipplePalette
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dp
import com.roy.android.ripple.widgets.AvatarView
import java.util.Date

internal data class DialogSummary(val userId: Int, val peerId: Int, val last: ChatMessage?, val draft: String, val unread: Int, val profile: UserProfile?)

internal class DialogListAdapter(private val openChat: () -> Unit) :
  BaseListAdapter<DialogSummary, DialogListAdapter.Holder>({ it.userId }) {

  class Holder(
    root: LinearLayout,
    val avatar: AvatarView,
    val name: TextView,
    val time: TextView,
    val summary: TextView,
    val badge: TextView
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
      this.setPaddingRelative(context.dp(8), 0, 0, 0)
    }
    val header = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(name, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(time, WRAP_CONTENT, WRAP_CONTENT)
    }
    val summary = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
      this.setPadding(0, context.dp(3), 0, 0)
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
    }
    val badge = TextView(context).apply {
      val fill = context.palette().actionIcon
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTypeface(Typeface.DEFAULT, Typeface.BOLD)
      this.setTextColor(RipplePalette.onSwatch(fill))
      this.gravity = Gravity.CENTER
      this.minWidth = context.dp(22)
      this.minHeight = context.dp(22)
      this.setPadding(context.dp(6), 0, context.dp(6), 0)
      this.background = GradientDrawable().apply {
        this.setColor(fill)
        this.cornerRadius = context.dp(24).toFloat()
      }
    }
    val preview = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(summary, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(badge, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.marginStart = context.dp(8)
      })
    }
    val details = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPaddingRelative(context.dp(16), 0, 0, 0)
      this.addView(header, MATCH_PARENT, WRAP_CONTENT)
      this.addView(preview, MATCH_PARENT, WRAP_CONTENT)
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.gravity = Gravity.CENTER_VERTICAL
      this.setPadding(context.dp(16), context.dp(12), context.dp(16), context.dp(12))
      val ripple = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, ripple, true)
      this.setBackgroundResource(ripple.resourceId)
      this.addView(avatar, context.dp(48), context.dp(48))
      this.addView(details, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.setOnClickListener { openChat() }
    }
    return Holder(root, avatar, name, time, summary, badge)
  }

  override fun onViewRecycled(holder: Holder) = EmojiText.release(holder.summary)

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    val peer = row.profile?.name ?: context.getString(demoName(row.peerId))
    val last = row.last
    holder.run {
      avatar.bind(row.peerId, peer, row.profile?.photo)
      name.text = peer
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
        val text = when {
          row.draft.isNotBlank()    -> context.getString(R.string.chat_draft, row.draft)
          null == last              -> context.getString(R.string.chat_no_messages)
          row.userId == last.sender -> context.getString(R.string.chat_outgoing, last.summary(context))
          else                      -> last.summary(context)
        }
        EmojiText.show(it, text)
      }
    }
  }
}
