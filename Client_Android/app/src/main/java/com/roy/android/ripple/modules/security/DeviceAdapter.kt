package com.roy.android.ripple.modules.security

import android.graphics.Typeface
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.button.MaterialButton
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi

internal data class DeviceRow(
  val key: String,
  val title: String,
  val detail: String = "",
  val code: String = "",
  val primary: Int = 0,
  val secondary: Int = 0,
  val enabled: Boolean = true
)

internal class DeviceAdapter(private val select: (String, Boolean) -> Unit) :
  BaseListAdapter<DeviceRow, DeviceAdapter.Holder>({ it.key }) {

  class Holder(
    root: LinearLayout, val title: TextView, val detail: TextView, val code: TextView,
    val primary: MaterialButton, val secondary: MaterialButton
  ) : RecyclerView.ViewHolder(root)

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val colors = context.palette()
    val title = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium)
      this.setTextColor(colors.text)
    }
    val detail = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setTextColor(colors.muted)
      this.setPadding(0, 4.dpi, 0, 4.dpi)
    }
    val code = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.textSize = 24f
      this.typeface = Typeface.MONOSPACE
      this.setTextColor(colors.actionText)
      this.setPadding(0, 24.dpi, 0, 24.dpi)
      this.textDirection = TextView.TEXT_DIRECTION_LTR
    }
    val primary = MaterialButton(context)
    val secondary = MaterialButton(context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle)
    val root = LinearLayout(context).apply {
      this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(20.dpi, 14.dpi, 20.dpi, 10.dpi)
      this.addView(title, MATCH_PARENT, WRAP_CONTENT)
      this.addView(detail, MATCH_PARENT, WRAP_CONTENT)
      this.addView(code, MATCH_PARENT, WRAP_CONTENT)
      this.addView(primary, MATCH_PARENT, WRAP_CONTENT)
      this.addView(secondary, MATCH_PARENT, WRAP_CONTENT)
    }
    return Holder(root, title, detail, code, primary, secondary)
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val row = getItem(position)
    holder.title.text = row.title
    holder.detail.let {
      it.text = row.detail
      it.isVisible = row.detail.isNotEmpty()
    }
    holder.code.let {
      it.text = row.code
      it.isVisible = row.code.isNotEmpty()
    }
    fun button(view: MaterialButton, label: Int, primary: Boolean) {
      view.isVisible = 0 != label
      view.isEnabled = row.enabled
      if (0 != label) {
        view.setText(label)
        view.setOnClickListener {
          val index = holder.bindingAdapterPosition
          if (index in currentList.indices && row == getItem(index)) {
            select(row.key, primary)
          }
        }
      }
    }
    button(holder.primary, row.primary, true)
    button(holder.secondary, row.secondary, false)
  }
}
