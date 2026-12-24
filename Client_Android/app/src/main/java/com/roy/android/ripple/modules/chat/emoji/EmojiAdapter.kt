package com.roy.android.ripple.modules.chat.emoji

import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.RippleDrawable
import android.util.TypedValue
import android.view.Gravity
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
import com.roy.android.ripple.modules.chat.chatDp
import com.roy.android.ripple.modules.theme.palette

internal class EmojiAdapter(
  private val choose: (EmojiGroup) -> Unit,
  private val variants: ((EmojiGroup) -> Unit)? = null,
  private val categories: IntArray? = null
) : BaseListAdapter<EmojiGroup, EmojiAdapter.Holder>({ it.choices.first() }) {
  class Holder(root: FrameLayout, val glyph: TextView, val marker: TextView) : RecyclerView.ViewHolder(root)

  var selectedPage = 0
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
    val size = context.chatDp(46)
    val glyph = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.includeFontPadding = false
      this.setTextSize(TypedValue.COMPLEX_UNIT_DIP, if (null == categories) { 26f } else { 20f })
      this.importantForAccessibility = TextView.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val marker = TextView(context).apply {
      this.setText(R.string.emoji_marker)
      this.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 11f)
      this.setTextColor(colors.muted)
      this.importantForAccessibility = TextView.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val root = FrameLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(if (null == variants) { size } else { MATCH_PARENT }, size)
      this.isFocusable = true
      this.addView(glyph, MATCH_PARENT, MATCH_PARENT)
      this.addView(marker, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.END))
      val feedback = ColorStateList.valueOf(ColorUtils.setAlphaComponent(colors.text, 32))
      this.foreground = RippleDrawable(feedback, null, ColorDrawable(Color.WHITE))
    }
    return Holder(root, glyph, marker)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val group = getItem(position)
    val symbol = group.choices.first()
    val hasVariants = null != variants && 1 < group.choices.size
    EmojiText.show(holder.glyph, symbol)
    holder.marker.isVisible = hasVariants
    holder.itemView.let { cell ->
      val context = cell.context
      cell.isSelected = null != categories && selectedPage == group.page
      cell.setBackgroundColor(if (cell.isSelected) { ColorUtils.setAlphaComponent(context.palette().actionIcon, 36) } else { Color.TRANSPARENT })
      cell.contentDescription = when {
        null != categories -> context.getString(categories[group.page])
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
}
