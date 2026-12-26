package com.roy.android.ripple.modules.theme

import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import com.google.android.material.color.DynamicColors
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView

internal class ThemeActivity : BaseActivity<ThemePresenter>() {
  override val route = RippleRoutes.THEME
  override val presenter = ThemePresenter()
  override val titleRes = R.string.drawer_theme

  private lateinit var list: RecyclerListView

  override fun createBody(): View {
    list = RecyclerListView(context).apply {
      this.trackBar()
      this.id = R.id.theme_palette
      this.layoutManager = LinearLayoutManager(context)
      this.itemAnimator = null
      this.clipToPadding = false
      this.isVerticalScrollBarEnabled = true
      this.setBackgroundColor(context.palette().surface)
      this.setPadding(16.dpi, 12.dpi, 16.dpi, 32.dpi)
      this.addOnLayoutChangeListener { view, left, _, right, _, _, _, _, _ ->
        val inset = maxOf(16.dpi, (right - left - 560.dpi) / 2)
        if (inset != view.paddingLeft) {
          view.setPadding(inset, view.paddingTop, inset, view.paddingBottom)
        }
      }
      this.adapter = ThemePaletteAdapter(presenter, DynamicColors.isDynamicColorAvailable())
    }
    return list
  }

  override fun onDestroy() {
    list.adapter = null
  }
}
