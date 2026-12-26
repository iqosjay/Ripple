package com.roy.android.ripple.modules.theme

import android.content.Context
import android.content.ContextWrapper
import android.content.res.Configuration
import android.graphics.Color
import android.view.View
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.view.ContextThemeWrapper
import androidx.core.graphics.ColorUtils
import com.google.android.material.R as Material
import com.google.android.material.color.DynamicColors
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R

internal interface PaletteHost {
  fun changePalette(source: View, save: () -> Unit)
}

internal enum class AppearanceMode(val value: Int, val label: Int) {
  SYSTEM(-1, R.string.language_system),
  LIGHT(1, R.string.drawer_theme_day),
  DARK(2, R.string.drawer_theme_night)
}

internal fun Context.appearancePreferences() = getSharedPreferences("appearance", Context.MODE_PRIVATE)

internal fun Context.appearanceMode(): AppearanceMode {
  val id = appearancePreferences().getInt("night_mode", AppearanceMode.SYSTEM.value)
  return AppearanceMode.entries.firstOrNull { it.value == id } ?: AppearanceMode.SYSTEM
}

internal fun Context.themeHost(): AppCompatActivity {
  var owner = this
  while (owner is ContextWrapper && owner !is AppCompatActivity) {
    owner = owner.baseContext
  }
  return owner as AppCompatActivity
}

internal fun Context.selectMode(source: View, mode: AppearanceMode) {
  val current = appearanceMode()
  if (mode == current) {
    return
  }
  fun save() {
    appearancePreferences().edit().putInt("night_mode", mode.value).apply()
  }
  if (isDark(mode) == isDark(current)) {
    save()
  } else {
    (themeHost() as PaletteHost).changePalette(source, ::save)
  }
}

internal fun Context.toggleMode(source: View) {
  selectMode(source, if (palette().dark) { AppearanceMode.LIGHT } else { AppearanceMode.DARK })
}

private fun Context.isDark(mode: AppearanceMode) = when (mode) {
  AppearanceMode.SYSTEM -> Configuration.UI_MODE_NIGHT_YES == (applicationContext.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK)
  AppearanceMode.LIGHT  -> false
  AppearanceMode.DARK   -> true
}

internal val logoViolet = 0xFF4014B8.toInt()
internal val appearanceSeeds = listOf(
  logoViolet,
  0xFF0061A4.toInt(),
  0xFF006B5F.toInt(),
  0xFFA33964.toInt(),
  0xFF8B5000.toInt()
)

private val schemeOverlays = listOf(
  0,
  R.style.RippleOcean,
  R.style.RippleTeal,
  R.style.RippleRose,
  R.style.RippleAmber
)

internal const val WALLPAPER_COLORS = "wallpaper_colors"

// Custom MD2 pairs are kept in preferences for downgrade compatibility only.
internal fun Context.appearanceSeed(): Int {
  val stored = appearancePreferences().getInt("md3_seed", logoViolet)
  return stored.takeIf { it in appearanceSeeds } ?: logoViolet
}

internal fun Context.paletteForSeed(seed: Int): RipplePalette = RippleTheme(themeHost(), seed).colors

// Resolve the mode before reading any resources. The mounted view tree owns one immutable palette.
internal class RippleTheme(base: Context, preview: Int? = null) : ContextThemeWrapper(base, R.style.Theme_Ripple) {
  val colors: RipplePalette

  init {
    val dark = base.isDark(base.appearanceMode())
    applyOverrideConfiguration(Configuration().apply {
      this.uiMode = if (dark) { Configuration.UI_MODE_NIGHT_YES } else { Configuration.UI_MODE_NIGHT_NO }
    })
    val seed = preview ?: base.appearanceSeed()
    val wallpaper = null == preview && DynamicColors.isDynamicColorAvailable() && base.appearancePreferences().getBoolean(WALLPAPER_COLORS, false)
    if (wallpaper) {
      theme.applyStyle(Material.style.ThemeOverlay_Material3_DynamicColors_DayNight, true)
    } else {
      val overlay = schemeOverlays.getOrNull(appearanceSeeds.indexOf(seed)) ?: 0
      if (0 != overlay) {
        theme.applyStyle(overlay, true)
      }
    }
    colors = RipplePalette(this, dark, wallpaper)
  }
}

internal fun Context.palette(): RipplePalette {
  var owner = this
  while (owner is ContextWrapper) {
    if (owner is RippleTheme) {
      return owner.colors
    }
    owner = owner.baseContext
  }
  return RippleTheme(this).colors
}

internal class RipplePalette(context: Context, val dark: Boolean, val wallpaper: Boolean) {
  val brand = MaterialColors.getColor(context, androidx.appcompat.R.attr.colorPrimary, context.getColor(R.color.primary))
  val onBrand = MaterialColors.getColor(context, Material.attr.colorOnPrimary, context.getColor(R.color.on_primary))
  val primary = brand
  val primaryContainer = MaterialColors.getColor(context, Material.attr.colorPrimaryContainer, context.getColor(R.color.primary_container))
  val onPrimaryContainer = MaterialColors.getColor(context, Material.attr.colorOnPrimaryContainer, context.getColor(R.color.on_primary_container))
  val secondaryContainer = MaterialColors.getColor(context, Material.attr.colorSecondaryContainer, context.getColor(R.color.secondary_container))
  val onSecondaryContainer = MaterialColors.getColor(context, Material.attr.colorOnSecondaryContainer, context.getColor(R.color.on_secondary_container))
  val secondary = MaterialColors.getColor(context, Material.attr.colorSecondary, context.getColor(R.color.secondary))
  val onSecondary = MaterialColors.getColor(context, Material.attr.colorOnSecondary, context.getColor(R.color.on_secondary))
  val tertiary = MaterialColors.getColor(context, Material.attr.colorTertiary, context.getColor(R.color.tertiary))
  val onTertiary = MaterialColors.getColor(context, Material.attr.colorOnTertiary, context.getColor(R.color.on_tertiary))
  val tertiaryContainer = MaterialColors.getColor(context, Material.attr.colorTertiaryContainer, context.getColor(R.color.tertiary_container))
  val onTertiaryContainer = MaterialColors.getColor(context, Material.attr.colorOnTertiaryContainer, context.getColor(R.color.on_tertiary_container))
  val action = brand
  val onAction = onBrand
  val actionText = action
  val actionIcon = action
  val surface = MaterialColors.getColor(context, Material.attr.colorSurface, context.getColor(R.color.surface))
  val background = surface
  val containerLowest = MaterialColors.getColor(context, Material.attr.colorSurfaceContainerLowest, context.getColor(R.color.surface_container_lowest))
  val containerLow = MaterialColors.getColor(context, Material.attr.colorSurfaceContainerLow, context.getColor(R.color.surface_container_low))
  val container = MaterialColors.getColor(context, Material.attr.colorSurfaceContainer, context.getColor(R.color.surface_container))
  val containerHigh = MaterialColors.getColor(context, Material.attr.colorSurfaceContainerHigh, context.getColor(R.color.surface_container_high))
  val containerHighest = MaterialColors.getColor(context, Material.attr.colorSurfaceContainerHighest, context.getColor(R.color.surface_container_highest))
  val text = MaterialColors.getColor(context, Material.attr.colorOnSurface, context.getColor(R.color.ink))
  val muted = MaterialColors.getColor(context, Material.attr.colorOnSurfaceVariant, context.getColor(R.color.muted))
  val outline = MaterialColors.getColor(context, Material.attr.colorOutline, context.getColor(R.color.outline))
  val outlineVariant = MaterialColors.getColor(context, Material.attr.colorOutlineVariant, context.getColor(R.color.outline_variant))
  val error = MaterialColors.getColor(context, androidx.appcompat.R.attr.colorError, context.getColor(R.color.error))
  val onError = MaterialColors.getColor(context, Material.attr.colorOnError, context.getColor(R.color.on_error))
  val chatBackground = containerLow

  companion object {
    fun onSwatch(fill: Int) = if (4.5 <= ColorUtils.calculateContrast(Color.WHITE, fill)) { Color.WHITE } else { Color.BLACK }
  }
}
