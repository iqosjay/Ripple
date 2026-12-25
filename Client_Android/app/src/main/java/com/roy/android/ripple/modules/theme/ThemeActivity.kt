package com.roy.android.ripple.modules.theme

import android.view.View
import androidx.appcompat.app.AlertDialog
import androidx.recyclerview.widget.GridLayoutManager
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView

internal class ThemeActivity : BaseActivity<ThemePresenter>() {
  override val route = RippleRoutes.THEME
  override val presenter = ThemePresenter()
  override val titleRes = R.string.drawer_theme

  private lateinit var gallery: RecyclerListView
  private var dialog: AlertDialog? = null
  private val paletteHost get() = context.themeHost() as PaletteHost

  override fun configureActionbar() {
    super.configureActionbar()
    val dark = context.palette().dark
    val icon = DayNightDrawable(dark)
    val label = if (dark) { R.string.theme_mode_switch_light } else { R.string.theme_mode_switch_dark }
    actionbar.action(R.id.theme_mode, icon, context.getString(label), ::chooseMode) { button ->
      context.toggleMode(button)
    }
  }

  override fun createBody(): View {
    val choices = presenter.choices(context)
    val selected = presenter.selected(context, choices)
    actionbar.subtitle = selected.name
    val themes = ThemePaletteAdapter(choices, selected, { presentActivity(ThemeEditorActivity()) }, ::manage) { choice, swatch ->
      if (choice != selected) {
        gallery.stopScroll()
        paletteHost.changePalette(swatch) { presenter.select(context, choice) }
      }
    }
    val config = context.resources.configuration
    val columns = (config.screenWidthDp / (76f * config.fontScale.coerceAtLeast(1f))).toInt().coerceIn(2, 4)
    val grid = GridLayoutManager(context, columns).apply {
      this.spanSizeLookup = object : GridLayoutManager.SpanSizeLookup() {
        override fun getSpanSize(position: Int) = if (themes.isPreset(position)) { 1 } else { columns }
      }
    }
    gallery = RecyclerListView(context).apply {
      this.id = R.id.theme_palette
      this.layoutManager = grid
      this.itemAnimator = null
      this.clipToPadding = false
      this.isVerticalScrollBarEnabled = true
      val inset = 16.dpi
      this.setPadding(inset, inset, inset, inset)
      this.setBackgroundColor(context.palette().surface)
      this.adapter = themes
    }
    return gallery
  }

  private fun chooseMode(button: View) {
    val modes = AppearanceMode.entries
    val labels = modes.map { context.getString(it.label) }.toTypedArray()
    dialog = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
      .setTitle(R.string.theme_mode_title)
      .setSingleChoiceItems(labels, modes.indexOf(context.appearanceMode())) { picker, index ->
        picker.dismiss()
        context.selectMode(button, modes[index])
      }
      .setNegativeButton(android.R.string.cancel, null)
      .show()
  }

  private fun manage(choice: ThemeChoice, source: View) {
    val labels = arrayOf(context.getString(R.string.theme_edit), context.getString(R.string.theme_delete))
    dialog = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
      .setTitle(choice.name)
      .setItems(labels) { _, index ->
        if (0 == index) {
          presentActivity(ThemeEditorActivity(choice.id))
        } else {
          confirmDelete(choice, source)
        }
      }
      .show()
  }

  private fun confirmDelete(choice: ThemeChoice, source: View) {
    dialog = MaterialAlertDialogBuilder(context, R.style.DrawerDialog)
      .setMessage(context.getString(R.string.theme_remove, choice.name))
      .setPositiveButton(R.string.theme_delete) { _, _ ->
        paletteHost.changePalette(source) { presenter.remove(context, choice) }
      }
      .setNegativeButton(android.R.string.cancel, null)
      .show()
  }

  override fun onStop() {
    dialog?.dismiss()
    dialog = null
  }

  override fun onDestroy() {
    gallery.adapter = null
  }
}
