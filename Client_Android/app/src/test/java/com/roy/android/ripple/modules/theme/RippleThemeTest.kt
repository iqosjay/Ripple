package com.roy.android.ripple.modules.theme

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.pow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

class RippleThemeTest {
  private fun palettes(folder: String): Map<String, Map<String, Double>> {
    val xml = DocumentBuilderFactory.newInstance().newDocumentBuilder()
    val base = xml.parse(File("src/main/res/$folder/colors.xml"))
    val variants = xml.parse(File("src/main/res/$folder/tonal_schemes.xml")).getElementsByTagName("style")
    return buildMap {
      put("Ripple", roles(base.getElementsByTagName("color")))
      for (index in 0 until variants.length) {
        val variant = variants.item(index) as Element
        put(variant.getAttribute("name"), roles(variant.getElementsByTagName("item")))
      }
    }
  }

  private fun roles(entries: org.w3c.dom.NodeList): Map<String, Double> {
    return buildMap {
      for (index in 0 until entries.length) {
        val entry = entries.item(index) as Element
        val rgb = entry.textContent.removePrefix("#").toInt(16)
        fun linear(offset: Int): Double {
          val value = (rgb shr offset and 255) / 255.0
          return if (0.04045 >= value) { value / 12.92 } else { ((value + .055) / 1.055).pow(2.4) }
        }
        val name = when (val key = entry.getAttribute("name")) {
          "colorOnSurface"        -> "ink"
          "colorOnSurfaceVariant" -> "muted"
          else                    -> key.removePrefix("color").replace(Regex("[A-Z]")) { "_" + it.value.lowercase() }.removePrefix("_")
        }
        put(name, 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0))
      }
    }
  }

  @Test
  fun lightAndDarkContainMatchingRolesWithLegibleForegrounds() {
    val day = palettes("values")
    val night = palettes("values-night")
    assertEquals(appearanceSeeds.size, day.size)
    assertEquals(day.keys, night.keys)
    for ((name, light) in day) {
      verifyPair(light, night.getValue(name))
    }
  }

  private fun verifyPair(light: Map<String, Double>, dark: Map<String, Double>) {
    assertEquals(light.keys, dark.keys)
    assertTrue(light.getValue("surface") > dark.getValue("surface"))
    for (palette in listOf(light, dark)) {
      fun assertReadable(ink: String, surface: String) {
        val a = palette.getValue(ink)
        val b = palette.getValue(surface)
        val contrast = (maxOf(a, b) + .05) / (minOf(a, b) + .05)
        assertTrue("$ink on $surface has contrast $contrast", 4.5 <= contrast)
      }
      for (role in listOf("primary", "secondary", "tertiary", "error")) {
        assertReadable("on_$role", role)
        assertReadable("on_" + role + "_container", role + "_container")
      }
      for (surface in listOf("surface", "surface_container_lowest", "surface_container_low", "surface_container", "surface_container_high", "surface_container_highest")) {
        assertReadable("ink", surface)
        assertReadable("muted", surface)
      }
      assertReadable("primary", "surface")
      assertReadable("error", "surface")
    }
  }

  @Test
  fun fixedPalettesAndWallpaperAreMutuallyExclusive() {
    val presenter = ThemePresenter()
    assertEquals(listOf(0xFF4014B8, 0xFF0061A4, 0xFF006B5F, 0xFFA33964, 0xFF8B5000).map { it.toInt() }, appearanceSeeds)
    assertEquals(appearanceSeeds.size, presenter.names.size)
    for ((index, seed) in appearanceSeeds.withIndex()) {
      assertEquals(index, presenter.selection(seed, false))
      assertEquals(null, presenter.selection(seed, true))
    }
    assertEquals(0, presenter.selection(-1, false))
  }
}
