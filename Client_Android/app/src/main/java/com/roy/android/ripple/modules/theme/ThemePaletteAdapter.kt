package com.roy.android.ripple.modules.theme

import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.appcompat.widget.AppCompatImageButton
import androidx.appcompat.widget.TooltipCompat
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.utils.dpi

internal enum class ThemeRow { PREVIEW, CURATED, PRESET, PERSONAL, CREATE, SAVED }
internal data class ThemeEntry(val kind: ThemeRow, val choice: ThemeChoice? = null)

internal class ThemePaletteAdapter(
  choices: List<ThemeChoice>,
  private val selected: ThemeChoice,
  private val create: () -> Unit,
  private val manage: (ThemeChoice, View) -> Unit,
  private val select: (ThemeChoice, View) -> Unit
) : BaseListAdapter<ThemeEntry, ThemePaletteAdapter.Holder>({ it.kind to (it.choice?.id ?: it.choice?.primary) }) {
  open class Holder(view: View) : RecyclerView.ViewHolder(view)
  private class Cell(
    view: View,
    val color: ImageView,
    val dot: View,
    val label: TextView,
    val more: View?
  ) : Holder(view)

  init {
    submitList(buildList {
      add(ThemeEntry(ThemeRow.PREVIEW))
      add(ThemeEntry(ThemeRow.CURATED))
      choices.filter { null == it.id }.forEach { add(ThemeEntry(ThemeRow.PRESET, it)) }
      add(ThemeEntry(ThemeRow.PERSONAL))
      add(ThemeEntry(ThemeRow.CREATE))
      choices.filter { null != it.id }.forEach { add(ThemeEntry(ThemeRow.SAVED, it)) }
    })
  }

  fun isPreset(position: Int) = ThemeRow.PRESET == getItem(position).kind

  override fun getItemViewType(position: Int) = getItem(position).kind.ordinal

  private fun View.ripple() {
    val value = TypedValue()
    context.theme.resolveAttribute(android.R.attr.selectableItemBackground, value, true)
    setBackgroundResource(value.resourceId)
    isFocusable = true
  }

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val kind = ThemeRow.entries[viewType]
    val colors = context.palette()
    val holder = when (kind) {
      ThemeRow.PREVIEW                    -> Holder(ThemePreview(context))
      ThemeRow.PRESET, ThemeRow.SAVED     -> cell(context, ThemeRow.SAVED == kind)
      ThemeRow.CURATED, ThemeRow.PERSONAL -> Holder(TextView(context).apply {
        this.textSize = 14f
        this.typeface = Typeface.DEFAULT_BOLD
        this.setTextColor(colors.muted)
        this.minHeight = 44.dpi
        this.gravity = Gravity.CENTER_VERTICAL
        this.setText(if (ThemeRow.CURATED == kind) { R.string.theme_curated } else { R.string.theme_personal })
        ViewCompat.setAccessibilityHeading(this, true)
      })
      ThemeRow.CREATE                     -> Holder(TextView(context).apply {
        this.setText(R.string.theme_new)
        this.gravity = Gravity.CENTER_VERTICAL
        this.textSize = 16f
        this.setTextColor(colors.text)
        this.minHeight = 56.dpi
        this.compoundDrawablePadding = 20.dpi
        this.setPaddingRelative(12.dpi, 0, 12.dpi, 0)
        val plus = AppCompatResources.getDrawable(context, R.drawable.ic_theme_add)?.mutate()
        plus?.setTint(colors.actionIcon)
        this.setCompoundDrawablesRelativeWithIntrinsicBounds(plus, null, null, null)
        this.ripple()
        this.setOnClickListener { create() }
      })
    }
    val height = if (ThemeRow.PREVIEW == kind) { 180.dpi } else { WRAP_CONTENT }
    holder.itemView.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, height)
    return holder
  }

  private fun cell(context: Context, saved: Boolean): Cell {
    val color = ImageView(context).apply {
      this.id = R.id.swatch_circle
      this.scaleType = ImageView.ScaleType.CENTER
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    val dot = View(context)
    val pair = FrameLayout(context).apply {
      this.addView(color, FrameLayout.LayoutParams(48.dpi, 48.dpi, Gravity.CENTER))
      this.addView(dot, FrameLayout.LayoutParams(14.dpi, 14.dpi, Gravity.END or Gravity.BOTTOM))
    }
    val label = TextView(context).apply {
      this.textSize = if (saved) { 16f } else { 12f }
      this.maxLines = 1
      this.ellipsize = TextUtils.TruncateAt.END
      this.setTextColor(context.palette().text)
    }
    val more = if (saved) {
      AppCompatImageButton(context).apply {
        this.setImageResource(R.drawable.ic_theme_more)
        this.setColorFilter(context.palette().actionIcon)
        this.ripple()
      }
    } else {
      null
    }
    val root = LinearLayout(context).apply {
      this.orientation = if (saved) { LinearLayout.HORIZONTAL } else { LinearLayout.VERTICAL }
      this.gravity = Gravity.CENTER
      this.minimumHeight = if (saved) { 64.dpi } else { 84.dpi }
      this.ripple()
      this.addView(pair, 52.dpi, 52.dpi)
      if (null != more) {
        label.setPaddingRelative(16.dpi, 0, 8.dpi, 0)
        this.addView(label, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        this.addView(more, 48.dpi, 48.dpi)
      } else {
        label.gravity = Gravity.CENTER
        this.addView(label, MATCH_PARENT, WRAP_CONTENT)
      }
    }
    return Cell(root, color, dot, label, more)
  }

  private fun disc(fill: Int) = GradientDrawable().apply {
    this.shape = GradientDrawable.OVAL
    this.setColor(fill)
    this.setStroke(1.dpi, ColorUtils.setAlphaComponent(RipplePalette.onSwatch(fill), 76))
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    if (holder !is Cell) {
      return
    }
    val choice = requireNotNull(getItem(position).choice)
    val context = holder.itemView.context
    holder.run {
      color.let {
        val ink = if (choice == selected && android.graphics.Color.WHITE == choice.primary) {
          choice.accent
        } else {
          RipplePalette.onSwatch(choice.primary)
        }
        it.background = disc(choice.primary).apply {
          if (choice == selected) {
            this.setStroke(2.dpi, ink)
          }
        }
        it.setImageResource(if (choice == selected) { R.drawable.ic_theme_check } else { 0 })
        it.setColorFilter(ink)
      }
      dot.background = disc(choice.accent)
      label.text = choice.name
      itemView.let {
        it.isSelected = choice == selected
        it.setOnClickListener { anchor -> select(choice, anchor) }
        TooltipCompat.setTooltipText(it, choice.name)
      }
      more?.let {
        it.contentDescription = context.getString(R.string.theme_manage, choice.name)
        it.setOnClickListener { anchor -> manage(choice, anchor) }
      }
    }
  }
}
