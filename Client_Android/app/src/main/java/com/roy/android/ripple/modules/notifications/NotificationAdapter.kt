package com.roy.android.ripple.modules.notifications

import android.content.Context
import android.graphics.Bitmap
import android.graphics.drawable.GradientDrawable
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.R as Material
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.AvatarView

internal enum class NoticeAction {
  ACCEPT, DECLINE, MESSAGE, DETAILS
}

internal sealed class NoticeRow(val key: String) {
  data class Section(val title: Int) : NoticeRow("section/$title")
  data class Item(
    val event: Notice,
    val enabled: Boolean,
    val canMessage: Boolean,
    val photo: Bitmap?
  ) : NoticeRow(event.key)
}

internal class NotificationAdapter(
  private val select: (Notice, NoticeAction) -> Unit
) : BaseListAdapter<NoticeRow, RecyclerView.ViewHolder>({ it.key }) {
  private class Section(val label: TextView) : RecyclerView.ViewHolder(label)

  private class Entry(
    view: View,
    val avatar: AvatarView,
    val icon: ImageView,
    val title: TextView,
    val description: TextView,
    val timestamp: TextView,
    val actions: LinearLayout,
    val decline: View,
    val confirm: TextView
  ) : RecyclerView.ViewHolder(view) {
    var bound: Notice? = null
  }

  override fun getItemViewType(position: Int) = if (getItem(position) is NoticeRow.Section) { 0 } else { 1 }

  private fun label(context: Context, style: Int, ink: Int) = TextView(context).apply {
    this.setTextAppearance(style)
    this.setTextColor(ink)
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder {
    val context = parent.context
    val colors = context.palette()
    if (0 == viewType) {
      val header = label(context, Material.style.TextAppearance_Material3_TitleSmall, colors.primary).apply {
        this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
        this.setPadding(16.dpi, 20.dpi, 16.dpi, 4.dpi)
      }
      androidx.core.view.ViewCompat.setAccessibilityHeading(header, true)
      return Section(header)
    }

    val avatar = AvatarView(context)
    val icon = ImageView(context).apply {
      this.background = GradientDrawable().apply {
        this.shape = GradientDrawable.OVAL
        this.setColor(colors.primaryContainer)
      }
      this.setColorFilter(colors.onPrimaryContainer)
      this.setPadding(12.dpi, 12.dpi, 12.dpi, 12.dpi)
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val artwork = FrameLayout(context).apply {
      this.addView(avatar, MATCH_PARENT, MATCH_PARENT)
      this.addView(icon, MATCH_PARENT, MATCH_PARENT)
    }
    val title = label(context, Material.style.TextAppearance_Material3_TitleMedium, colors.text)
    val timestamp = label(context, Material.style.TextAppearance_Material3_LabelSmall, colors.muted)
    val description = label(context, Material.style.TextAppearance_Material3_BodyMedium, colors.muted)
    val heading = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER_VERTICAL
      this.addView(title, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(timestamp, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.marginStart = 8.dpi })
    }
    val summary = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(heading, MATCH_PARENT, WRAP_CONTENT)
      this.addView(description, MATCH_PARENT, WRAP_CONTENT)
    }
    val text = LinearLayout(context).apply {
      this.addView(artwork, 48.dpi, 48.dpi)
      this.addView(summary, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { this.marginStart = 16.dpi })
    }
    val decline = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.group_decline)
      this.minimumHeight = 48.dpi
    }
    val confirm = rippleButton(context).apply { this.minimumHeight = 48.dpi }
    val actions = LinearLayout(context).apply {
      this.gravity = Gravity.END
      this.setPadding(0, 6.dpi, 0, 0)
      this.addView(decline, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { this.marginEnd = 8.dpi })
      this.addView(confirm, WRAP_CONTENT, WRAP_CONTENT)
    }
    val line = View(context).apply { this.setBackgroundColor(colors.outlineVariant) }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 0)
      this.addView(text, MATCH_PARENT, WRAP_CONTENT)
      this.addView(actions, MATCH_PARENT, WRAP_CONTENT)
      this.addView(line, LinearLayout.LayoutParams(MATCH_PARENT, 1).apply {
        this.marginStart = 64.dpi
        this.topMargin = 12.dpi
      })
    }
    return Entry(root, avatar, icon, title, description, timestamp, actions, decline, confirm)
  }

  override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
    when (val row = getItem(position)) {
      is NoticeRow.Section -> (holder as Section).label.setText(row.title)
      is NoticeRow.Item    -> bind(holder as Entry, row)
    }
  }

  private fun bind(holder: Entry, row: NoticeRow.Item) {
    val event = row.event
    val context = holder.itemView.context
    val security = event.security
    val previous = holder.bound
    holder.bound = event
    holder.icon.isVisible = null != security
    holder.avatar.isVisible = null == security
    if (null != security) {
      holder.icon.setImageResource(security.icon)
    } else {
      holder.avatar.bind(event.subject, event.title, row.photo)
    }
    holder.title.text = event.title
    holder.timestamp.let {
      it.isVisible = 0L < event.timeMs
      if (it.isVisible) {
        it.text = DateUtils.formatDateTime(context, event.timeMs, if (DateUtils.isToday(event.timeMs)) {
          DateUtils.FORMAT_SHOW_TIME
        } else {
          DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH
        })
      }
    }
    holder.description.text = event.description(context)
    val incoming = NoticeStatus.INCOMING == event.status
    val action = when {
      null != security -> NoticeAction.DETAILS
      incoming         -> NoticeAction.ACCEPT
      row.canMessage   -> NoticeAction.MESSAGE
      else             -> null
    }
    holder.actions.isVisible = null != action
    holder.decline.let {
      it.isVisible = incoming
      it.isEnabled = row.enabled
      it.setOnClickListener { select(event, NoticeAction.DECLINE) }
    }
    if (null != action) {
      holder.confirm.let {
        it.isEnabled = !incoming || row.enabled
        it.setText(when (action) {
          NoticeAction.DETAILS -> R.string.notice_details
          NoticeAction.MESSAGE -> R.string.chat_send
          else                 -> R.string.group_accept
        })
        it.setOnClickListener { select(event, action) }
      }
    }
    // Only animate an acknowledged state change on the original, still bound row.
    if (null != previous && previous.key == event.key && previous.status != event.status) {
      val feedback = if (null == action) { holder.description } else { holder.actions }
      feedback.let {
        it.alpha = 0f
        it.scaleX = 0.92f
        it.scaleY = 0.92f
        it.animate().alpha(1f).scaleX(1f).scaleY(1f).setDuration(180L).start()
      }
    }
  }

  override fun onViewRecycled(holder: RecyclerView.ViewHolder) {
    if (holder is Entry) {
      holder.bound = null
      listOf(holder.actions, holder.description).forEach {
        it.animate().cancel()
        it.alpha = 1f
        it.scaleX = 1f
        it.scaleY = 1f
      }
    }
    super.onViewRecycled(holder)
  }

  private fun Notice.description(context: Context): String {
    val label = when (status) {
      NoticeStatus.INCOMING  -> if (0 < group) { R.string.notice_join } else { R.string.notice_add }
      NoticeStatus.WAITING   -> R.string.contact_waiting
      NoticeStatus.ACCEPTED  -> if (0 < group) { R.string.notice_join_approved } else { R.string.notice_accepted }
      NoticeStatus.DECLINED  -> if (0 < group) { R.string.notice_join_declined } else { R.string.notice_declined }
      NoticeStatus.CONNECTED -> R.string.notice_connected
      NoticeStatus.SECURITY  -> return security?.description.orEmpty()
    }
    val summary = if (0 < group) { context.getString(label, groupName) } else { context.getString(label) }
    return context.getString(R.string.notice_summary, context.getString(R.string.public_id, subject.toString()), summary)
  }
}
