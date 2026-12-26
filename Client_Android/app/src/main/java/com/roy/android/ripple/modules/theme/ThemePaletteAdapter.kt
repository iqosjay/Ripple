package com.roy.android.ripple.modules.theme

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.ShapeDrawable
import android.graphics.drawable.shapes.Shape
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.content.res.AppCompatResources
import androidx.appcompat.widget.AppCompatImageButton
import androidx.appcompat.widget.TooltipCompat
import androidx.core.view.ViewCompat
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.R as Material
import com.google.android.material.button.MaterialButton
import com.google.android.material.button.MaterialButtonToggleGroup
import com.google.android.material.materialswitch.MaterialSwitch
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.utils.dpi

internal enum class ThemeRow { PREVIEW, MODE, PALETTE, WALLPAPER }

internal class ThemePaletteAdapter(
  private val presenter: ThemePresenter,
  wallpaperAvailable: Boolean
) : BaseListAdapter<ThemeRow, ThemePaletteAdapter.Holder>({ it }) {
  class Holder(view: View) : RecyclerView.ViewHolder(view)

  init {
    submitList(ThemeRow.entries.filter { wallpaperAvailable || ThemeRow.WALLPAPER != it })
  }

  override fun getItemViewType(position: Int) = getItem(position).ordinal

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    val view = when (ThemeRow.entries[viewType]) {
      ThemeRow.PREVIEW   -> ThemePreview(context)
      ThemeRow.MODE      -> modes(context)
      ThemeRow.PALETTE   -> swatches(context)
      ThemeRow.WALLPAPER -> MaterialSwitch(context).apply {
        this.setText(R.string.theme_wallpaper)
        this.setTextAppearance(Material.style.TextAppearance_Material3_BodyLarge)
        this.setTextColor(context.palette().text)
        this.switchPadding = 16.dpi
        this.minHeight = 64.dpi
        this.isChecked = context.palette().wallpaper
        this.setOnClickListener { presenter.wallpaper(it, isChecked) }
      }
    }
    view.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
    return Holder(view)
  }

  // Each section has one view type and the host remounts the whole stack on a palette change.
  override fun onBindViewHolder(holder: Holder, position: Int) {}

  private fun section(context: Context, heading: String) = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.setPadding(0, 24.dpi, 0, 0)
    this.addView(TextView(context).apply {
      this.text = heading
      this.setTextAppearance(Material.style.TextAppearance_Material3_TitleSmall)
      this.setTextColor(context.palette().brand)
      this.setPadding(0, 0, 0, 8.dpi)
      ViewCompat.setAccessibilityHeading(this, true)
    })
  }

  private fun modes(context: Context): View {
    val section = section(context, context.getString(R.string.theme_mode_title))
    val group = MaterialButtonToggleGroup(context).apply {
      this.isSingleSelection = true
      this.isSelectionRequired = true
    }
    val modes = listOf(AppearanceMode.LIGHT, AppearanceMode.SYSTEM, AppearanceMode.DARK)
    val buttons = modes.map { mode ->
      MaterialButton(context, null, Material.attr.materialButtonOutlinedStyle).apply {
        this.id = View.generateViewId()
        this.setText(if (AppearanceMode.SYSTEM == mode) { R.string.theme_system } else { mode.label })
        this.contentDescription = context.getString(mode.label)
        this.isAllCaps = false
        this.minWidth = 48.dpi
        this.minHeight = 48.dpi
        this.setPaddingRelative(8.dpi, 8.dpi, 8.dpi, 8.dpi)
        this.iconPadding = 4.dpi
        this.iconSize = 18.dpi
        this.iconGravity = MaterialButton.ICON_GRAVITY_TEXT_START
        this.setOnClickListener { context.selectMode(it, mode) }
      }
    }
    for (button in buttons) {
      group.addView(button, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    val active = buttons[modes.indexOf(context.appearanceMode())]
    group.check(active.id)
    active.setIconResource(R.drawable.ic_theme_check)
    group.addOnButtonCheckedListener { layout, id, checked ->
      layout.findViewById<MaterialButton>(id)?.setIconResource(if (checked) { R.drawable.ic_theme_check } else { 0 })
    }
    // Keep the labels legible in split screen and with large accessibility fonts.
    val minimum = buttons.maxOf { it.paint.measureText(it.text.toString()).toInt() + 40.dpi } * buttons.size
    group.addOnLayoutChangeListener { _, left, _, right, _, _, _, _, _ ->
      val vertical = right - left < minimum
      val direction = if (vertical) { LinearLayout.VERTICAL } else { LinearLayout.HORIZONTAL }
      if (direction != group.orientation) {
        group.orientation = direction
        for (button in buttons) {
          // Vertical segments must share a stroke, even with large text.
          val inset = if (vertical) { 0 } else { 4.dpi }
          button.insetTop = inset
          button.insetBottom = inset
          button.layoutParams = if (vertical) {
            LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT)
          } else {
            LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f)
          }
        }
      }
    }
    section.addView(group, MATCH_PARENT, WRAP_CONTENT)
    return section
  }

  private fun swatches(context: Context): View {
    val selected = presenter.selection(context.appearanceSeed(), context.palette().wallpaper)
    val name = selected?.let { presenter.names[it] } ?: R.string.theme_wallpaper_name
    val section = section(context, context.getString(R.string.theme_color_title, context.getString(name)))
    val row = LinearLayout(context).apply {
      this.gravity = Gravity.CENTER
      this.minimumWidth = appearanceSeeds.size * 52.dpi
    }
    for ((index, seed) in appearanceSeeds.withIndex()) {
      val palette = context.paletteForSeed(seed)
      val active = selected == index
      val label = context.getString(presenter.names[index])
      val mark = AppCompatResources.getDrawable(context, R.drawable.ic_theme_check)?.mutate()
      mark?.setTint(palette.onBrand)
      val sample = ShapeDrawable(object : Shape() {
        override fun draw(canvas: Canvas, paint: Paint) {
          val unit = width / 52f
          val inset = unit * 4f
          paint.color = palette.brand
          canvas.drawArc(inset, inset, width - inset, height - inset, 180f, 180f, true, paint)
          paint.color = palette.secondaryContainer
          canvas.drawArc(inset, inset, width - inset, height - inset, 90f, 90f, true, paint)
          paint.color = palette.tertiaryContainer
          canvas.drawArc(inset, inset, width - inset, height - inset, 0f, 90f, true, paint)
          if (active) {
            paint.color = palette.brand
            canvas.drawCircle(width / 2f, height / 2f, 14f * unit, paint)
            mark?.let {
              val pad = (16f * unit).toInt()
              it.setBounds(pad, pad, width.toInt() - pad, height.toInt() - pad)
              it.draw(canvas)
            }
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 2f * unit
            canvas.drawCircle(width / 2f, height / 2f, 25f * unit, paint)
            paint.style = Paint.Style.FILL
          }
        }
      }).apply {
        this.intrinsicWidth = 52.dpi
        this.intrinsicHeight = 52.dpi
      }
      val button = AppCompatImageButton(context).apply {
        this.isSelected = active
        this.contentDescription = label
        this.scaleType = ImageView.ScaleType.CENTER
        val ripple = TypedValue()
        context.theme.resolveAttribute(android.R.attr.selectableItemBackgroundBorderless, ripple, true)
        this.setBackgroundResource(ripple.resourceId)
        this.setPadding(0, 0, 0, 0)
        this.setImageDrawable(sample)
        this.setOnClickListener { presenter.select(it, index) }
        TooltipCompat.setTooltipText(this, label)
      }
      row.addView(button, LinearLayout.LayoutParams(0, 64.dpi, 1f))
    }
    val strip = HorizontalScrollView(context).apply {
      this.isFillViewport = true
      this.isHorizontalScrollBarEnabled = false
      this.addView(row, WRAP_CONTENT, WRAP_CONTENT)
    }
    section.addView(strip, MATCH_PARENT, WRAP_CONTENT)
    return section
  }
}
