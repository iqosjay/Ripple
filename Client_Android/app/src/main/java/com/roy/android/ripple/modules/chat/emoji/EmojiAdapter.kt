package com.roy.android.ripple.modules.chat.emoji

import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.RippleDrawable
import android.graphics.drawable.StateListDrawable
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.TextView
import androidx.core.graphics.ColorUtils
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dp

internal class EmojiAdapter(
  private val choose: (EmojiGroup) -> Unit,
  private val variants: ((EmojiGroup) -> Unit)? = null,
  private val categories: IntArray? = null
) : BaseListAdapter<EmojiGroup, EmojiAdapter.Holder>({ it.choices.first() }) {
  class Holder(root: FrameLayout, val icon: EmojiIcon, val marker: TextView) : RecyclerView.ViewHolder(root)

  var selectedCategory = 0
    set(value) {
      if (field != value) {
        val previous = field
        field = value
        notifyItemChanged(previous)
        notifyItemChanged(value)
      }
    }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val colors = context.palette()
    val size = context.dp(46)
    val itemWidth = when {
      null != categories -> (parent.width / categories.size).coerceIn(context.dp(36), size)
      null != variants   -> MATCH_PARENT
      else               -> size
    }
    val iconSize = context.dp(if (null == categories) { 32 } else { 24 })
    val icon = EmojiIcon(context).apply {
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val marker = TextView(context).apply {
      this.setText(R.string.emoji_marker)
      this.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 11f)
      this.setTextColor(colors.muted)
      this.importantForAccessibility = TextView.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val insetX = context.dp(if (null == categories) { 4 } else { 2 })
    val insetY = context.dp(if (null == categories) { 4 } else { 7 })
    fun highlight(color: Int) = InsetDrawable(GradientDrawable().apply {
      this.cornerRadius = context.dp(10).toFloat()
      this.setColor(color)
    }, insetX, insetY, insetX, insetY)
    val root = FrameLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(itemWidth, size)
      this.isFocusable = true
      if (null != categories) {
        this.background = StateListDrawable().apply {
          this.addState(intArrayOf(android.R.attr.state_selected), highlight(ColorUtils.setAlphaComponent(colors.actionIcon, 38)))
        }
      }
      this.setPadding(0, 0, 0, 0)
      this.addView(icon, FrameLayout.LayoutParams(iconSize, iconSize, Gravity.CENTER))
      this.addView(marker, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.END))
      val feedback = ColorStateList.valueOf(ColorUtils.setAlphaComponent(colors.text, 32))
      this.foreground = RippleDrawable(feedback, null, highlight(Color.WHITE))
    }
    return Holder(root, icon, marker)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val group = getItem(position)
    val symbol = group.choices.first()
    val hasVariants = null != variants && 1 < group.choices.size
    holder.icon.bind(symbol)
    holder.marker.isVisible = hasVariants
    holder.itemView.let { cell ->
      val context = cell.context
      cell.isSelected = null != categories && selectedCategory == group.category
      cell.contentDescription = when {
        null != categories -> context.getString(categories[group.category])
        hasVariants        -> context.getString(R.string.emoji_variants, symbol)
        else               -> symbol
      }
      cell.setOnClickListener { choose(group) }
      if (hasVariants) {
        cell.setOnLongClickListener {
          variants?.invoke(group)
          true
        }
      } else {
        cell.setOnLongClickListener(null)
        cell.isLongClickable = false
      }
    }
  }

  override fun onViewRecycled(holder: Holder) {
    holder.icon.bind(null)
    holder.itemView.isSelected = false
  }
}
