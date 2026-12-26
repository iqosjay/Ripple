package com.roy.android.ripple.modules.theme

import android.view.View
import com.roy.android.ripple.R

internal class ThemePresenter {
  val names = listOf(R.string.theme_ripple, R.string.theme_ocean, R.string.theme_teal, R.string.theme_rose, R.string.theme_amber)

  fun selection(seed: Int, wallpaper: Boolean): Int? = if (wallpaper) {
    null
  } else {
    appearanceSeeds.indexOf(seed).coerceAtLeast(0)
  }

  fun select(source: View, index: Int) {
    val context = source.context
    val seed = appearanceSeeds[index]
    if (!context.palette().wallpaper && seed == context.appearanceSeed()) {
      return
    }
    (context.themeHost() as PaletteHost).changePalette(source) {
      context.appearancePreferences().edit().putInt("md3_seed", seed).putBoolean(WALLPAPER_COLORS, false).apply()
    }
  }

  // Keep the last fixed palette for when wallpaper colors are turned off.
  fun wallpaper(source: View, enabled: Boolean) {
    val context = source.context
    (context.themeHost() as PaletteHost).changePalette(source) {
      context.appearancePreferences().edit().putBoolean(WALLPAPER_COLORS, enabled).apply()
    }
  }
}
