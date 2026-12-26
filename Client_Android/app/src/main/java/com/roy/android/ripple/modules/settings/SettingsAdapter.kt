package com.roy.android.ripple.modules.settings

import android.graphics.Typeface
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.common.BaseListAdapter

internal data class SettingsRow(
  val title: Int,
  val summary: Int? = null,
  val selected: Boolean? = null,
  val heading: Boolean = false,
  val action: (() -> Unit)? = null
)

internal class SettingsAdapter(rows: List<SettingsRow>) : BaseListAdapter<SettingsRow, SettingsAdapter.Holder>({ it.title }) {
  class Holder(
    val root: LinearLayout,
    val title: TextView,
    val summary: TextView,
    val radio: RadioButton
  ) : RecyclerView.ViewHolder(root)

  init {
    submitList(rows)
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val unit = (4 * context.resources.displayMetrics.density).toInt()
    val title = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Subtitle1)
    }
    val summary = TextView(context).apply {
      this.setPadding(0, unit, 0, 0)
      this.setLineSpacing(unit.toFloat(), 1f)
    }
    val text = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(title, MATCH_PARENT, WRAP_CONTENT)
      this.addView(summary, MATCH_PARENT, WRAP_CONTENT)
    }
    val radio = RadioButton(context).apply {
      this.isClickable = false
      this.isFocusable = false
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.gravity = Gravity.CENTER_VERTICAL
      this.minimumHeight = unit * 14
      this.setPadding(unit * 5, unit * 3, unit * 5, unit * 3)
      this.addView(text, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      this.addView(radio, WRAP_CONTENT, WRAP_CONTENT)
      val value = TypedValue()
      context.theme.resolveAttribute(android.R.attr.selectableItemBackground, value, true)
      this.setBackgroundResource(value.resourceId)
    }
    return Holder(root, title, summary, radio)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    holder.run {
      val colors = root.context.palette()
      title.let {
        it.setText(row.title)
        it.setTextColor(if (row.heading) { colors.actionText } else { colors.text })
        it.textSize = if (row.heading) { 14f } else { 16f }
        it.typeface = if (row.heading) { Typeface.create("sans-serif-medium", Typeface.NORMAL) } else { Typeface.DEFAULT }
        androidx.core.view.ViewCompat.setAccessibilityHeading(it, row.heading)
      }
      root.minimumHeight = if (row.heading) { 44.dpi } else { 56.dpi }
      root.setPaddingRelative(20.dpi, if (row.heading) { 20.dpi } else { 12.dpi }, 20.dpi, if (row.heading) { 4.dpi } else { 12.dpi })
      summary.textSize = 14f
      summary.setTextColor(colors.muted)
      summary.let { label ->
        label.isVisible = null != row.summary
        row.summary?.let { label.setText(it) }
      }
      radio.let {
        it.isVisible = null != row.selected
        it.isChecked = row.selected ?: false
      }
      root.let {
        it.setOnClickListener { row.action?.invoke() }
        it.isClickable = null != row.action
        it.isFocusable = null != row.action
      }
    }
  }
}
