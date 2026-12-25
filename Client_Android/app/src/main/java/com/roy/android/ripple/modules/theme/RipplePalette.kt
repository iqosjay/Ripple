package com.roy.android.ripple.modules.theme

import android.content.Context
import android.content.ContextWrapper
import android.content.res.Configuration
import android.graphics.Color
import android.view.View
import androidx.appcompat.app.AppCompatActivity
import androidx.core.graphics.ColorUtils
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

internal fun Context.palette(): RipplePalette {
  val dark = isDark(appearanceMode())
  return appearancePreferences().run {
    RipplePalette(getInt("primary", Color.WHITE), getInt("accent", 0xFFDD2C00.toInt()), dark)
  }
}

// Keep Reader's selected primary intact when tinting dark surfaces.
internal class RipplePalette(val primary: Int, val action: Int, val dark: Boolean) {
  val brand = if (dark) { ColorUtils.blendARGB(0xFF121212.toInt(), primary, 0.12f) } else { primary }
  val background = when {
    dark                   -> ColorUtils.blendARGB(0xFF121212.toInt(), primary, 0.05f)
    Color.WHITE == primary -> 0xFFFAF9F6.toInt()
    else                   -> ColorUtils.blendARGB(0xFFFAFAFA.toInt(), primary, 0.05f)
  }
  val surface = if (dark) { ColorUtils.blendARGB(0xFF262626.toInt(), primary, 0.03f) } else { ColorUtils.blendARGB(Color.WHITE, primary, 0.02f) }
  val text = if (dark) { 0xFFF5F5F5.toInt() } else { 0xFF212121.toInt() }
  val muted = if (dark) { 0xFFBDBDBD.toInt() } else { 0xFF616161.toInt() }
  val chatBackground = if (!dark && Color.WHITE == primary) { 0xFFF7F3EC.toInt() } else { background }
  val outgoingBubble = when {
    dark                   -> ColorUtils.blendARGB(surface, action, 0.22f)
    Color.WHITE == primary -> 0xFFFFE6C8.toInt()
    else                   -> ColorUtils.blendARGB(surface, action, 0.14f)
  }
  val onBrand = onSwatch(brand)
  val onAction = onSwatch(action)
  val actionText by lazy(LazyThreadSafetyMode.NONE) { readable(4.5) }
  val actionIcon by lazy(LazyThreadSafetyMode.NONE) { readable(3.0) }

  private fun readable(minimum: Double): Int {
    val base = if (dark) { surface } else { background }
    val end = if (dark) { Color.WHITE } else { Color.BLACK }
    for (index in 0..32) {
      val color = ColorUtils.blendARGB(action, end, index / 32f)
      if (minimum <= ColorUtils.calculateContrast(color, base)) {
        return color
      }
    }
    return end
  }

  companion object {
    fun onSwatch(fill: Int) = if (4.5 <= ColorUtils.calculateContrast(Color.WHITE, fill)) { Color.WHITE } else { Color.BLACK }
  }
}
