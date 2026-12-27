package com.roy.android.ripple.modules.settings

import android.content.res.Resources
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.radiobutton.MaterialRadioButton
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal data class SettingsRow(
  val title: Int,
  val summary: Int? = null,
  val selected: Boolean? = null,
  val heading: Boolean = false,
  val action: (() -> Unit)? = null
)

internal class SettingsAdapter(rows: List<SettingsRow>, private val strings: Resources? = null) : BaseListAdapter<SettingsRow, SettingsAdapter.Holder>({ it.title }) {
  class Holder(
    val root: LinearLayout,
    val title: TextView,
    val summary: TextView,
    val radio: MaterialRadioButton
  ) : RecyclerView.ViewHolder(root)

  init {
    submitList(rows)
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val title = TextView(context)
    val summary = TextView(context).apply {
      this.setPadding(0, 4.dpi, 0, 0)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
    }
    val text = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.addView(title, MATCH_PARENT, WRAP_CONTENT)
      this.addView(summary, MATCH_PARENT, WRAP_CONTENT)
    }
    val radio = MaterialRadioButton(context).apply {
      this.isClickable = false
      this.isFocusable = false
    }
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.gravity = Gravity.CENTER_VERTICAL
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
      val labels = strings ?: root.resources
      title.let {
        it.text = labels.getText(row.title)
        val appearance = if (row.heading) {
          com.google.android.material.R.style.TextAppearance_Material3_TitleSmall
        } else {
          com.google.android.material.R.style.TextAppearance_Material3_BodyLarge
        }
        it.setTextAppearance(appearance)
        it.setTextColor(if (row.heading) { colors.actionText } else { colors.text })
        androidx.core.view.ViewCompat.setAccessibilityHeading(it, row.heading)
      }
      root.minimumHeight = when {
        row.heading         -> 44.dpi
        null != row.summary -> 72.dpi
        else                -> 56.dpi
      }
      root.setPaddingRelative(16.dpi, if (row.heading) { 20.dpi } else { 12.dpi }, 16.dpi, if (row.heading) { 4.dpi } else { 12.dpi })
      summary.setTextColor(colors.muted)
      summary.let { label ->
        label.isVisible = null != row.summary
        row.summary?.let { label.text = labels.getText(it) }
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
