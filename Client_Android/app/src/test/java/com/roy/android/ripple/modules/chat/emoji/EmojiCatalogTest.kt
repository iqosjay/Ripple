package com.roy.android.ripple.modules.chat.emoji

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EmojiCatalogTest {
  private val assets = File("src/main/assets/emoji")
  private val catalog = File(assets, "index.tsv").useLines { EmojiCatalog(it) }

  @Test
  fun everyChoiceIsOneSequenceAndHasAnImage() {
    val pack = ByteBuffer.wrap(File(assets, "emoji.pack").readBytes()).order(ByteOrder.LITTLE_ENDIAN)
    val count = pack.getInt(20)
    val ids = (0 until count).map { pack.getShort(32 + it * 20).toInt() and 0xffff }.toSet()
    val choices = catalog.groups.flatMap { it.choices }
    assertEquals(3_606, ids.size)
    assertEquals(3_739, choices.size)
    assertEquals((0..7).toList(), catalog.groups.map { it.category }.distinct())
    for (symbol in choices) {
      val key = requireNotNull(catalog.image(symbol))
      assertEquals(symbol, symbol.length, EmojiEditing.next(symbol + "a", 0))
      if (0 <= key) {
        assertTrue(symbol, (key and 0xffff) in ids)
      } else {
        val tones = -key - 1
        assertTrue(File(assets, "compound/0_${tones / 6 - 1}_0.png").isFile)
        assertTrue(File(assets, "compound/0_${tones % 6 - 1}_1.png").isFile)
      }
    }
  }

  @Test
  fun presentationSelectorsAndDirectionSurviveLookup() {
    assertEquals(0, catalog.image("😀"))
    assertEquals(catalog.image("❤"), catalog.image("❤️"))
    assertNull(catalog.image("❤\ufe0e"))
    assertNull(catalog.image("7"))
    val original = requireNotNull(catalog.image("🚶"))
    assertEquals(original or EmojiCatalog.MIRRORED, catalog.image("🚶‍➡️"))
    assertEquals(catalog.image("🤝🏽"), catalog.image("🫱🏽‍🫲🏽"))
  }
}
