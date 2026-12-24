package com.roy.android.ripple.modules.chat

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.text.format.DateFormat
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.palette
import java.util.Date

internal class ChatMessageAdapter(context: Context) : BaseListAdapter<ChatMessage, ChatMessageAdapter.Holder>({ it.id }) {
  private val dateFormat = DateFormat.getMediumDateFormat(context)
  private val timeFormat = DateFormat.getTimeFormat(context)
  var userId = 0

  class Holder(
    root: LinearLayout,
    val date: TextView,
    val message: TextView,
    val time: TextView
  ) : RecyclerView.ViewHolder(root)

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
      this.setPadding(0, context.chatDp(12), 0, context.chatDp(12))
    }
    val message = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(ink)
      this.maxWidth = context.chatDp(440)
      this.setTextIsSelectable(true)
    }
    val stamp = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Caption)
      this.setTextColor(muted)
      this.setPadding(0, context.chatDp(2), 0, 0)
    }
    val bubble = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.elevation = context.resources.displayMetrics.density
      this.background = GradientDrawable().apply {
        this.setColor(if (mine) { MaterialColors.layer(colors.surface, colors.action, 0.14f) } else { colors.surface })
        val radius = context.chatDp(16).toFloat()
        val tail = context.chatDp(4).toFloat()
        val right = mine == (View.LAYOUT_DIRECTION_LTR == parent.layoutDirection)
        val leftRadius = if (right) { radius } else { tail }
        val rightRadius = if (right) { tail } else { radius }
        this.cornerRadii = floatArrayOf(radius, radius, radius, radius, rightRadius, rightRadius, leftRadius, leftRadius)
      }
      this.setPadding(context.chatDp(12), context.chatDp(8), context.chatDp(12), context.chatDp(6))
      this.addView(message, WRAP_CONTENT, WRAP_CONTENT)
      this.addView(stamp, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.END
      })
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(0, context.chatDp(3), 0, context.chatDp(3))
      this.addView(date, MATCH_PARENT, WRAP_CONTENT)
      this.addView(bubble, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = if (mine) { Gravity.END } else { Gravity.START }
        this.marginStart = context.chatDp(if (mine) { 60 } else { 12 })
        this.marginEnd = context.chatDp(if (mine) { 12 } else { 60 })
      })
    }
    return Holder(root, date, message, stamp)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    val context = holder.itemView.context
    val instant = Date(row.time)
    val day = dateFormat.format(instant)
    holder.run {
      date.let {
        it.isVisible = 0 == position || day != dateFormat.format(Date(getItem(position - 1).time))
        it.text = day
      }
      message.let {
        it.text = row.text
        it.contentDescription = context.getString(R.string.chat_sender, context.getString(demoName(row.sender)), row.text)
      }
      time.text = timeFormat.format(instant)
    }
  }
}
