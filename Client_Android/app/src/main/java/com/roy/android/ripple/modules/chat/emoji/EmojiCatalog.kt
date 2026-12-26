package com.roy.android.ripple.modules.chat.emoji

import android.content.Context

internal data class EmojiGroup(val category: Int, val choices: List<String>)

internal class EmojiCatalog(lines: Sequence<String>) {
  companion object {
    const val MIRRORED = 0x10000
    @Volatile
    var instance: EmojiCatalog? = null
      private set

    @Synchronized
    fun get(context: Context) = instance ?: context.assets.open("emoji/index.tsv").bufferedReader()
      .useLines { EmojiCatalog(it) }
      .also { instance = it }
  }

  val groups: List<EmojiGroup>
  private val images = HashMap<String, Int>(5000)

  init {
    groups = lines.map { line ->
      val columns = line.split('\t')
      val choices = (1 until columns.size step 2).map { column ->
        val symbol = columns[column]
        images[normalize(symbol)] = columns[column + 1].toInt()
        symbol
      }
      EmojiGroup(columns.first().toInt(), choices)
    }.toList()
    // Some keyboards use the two-hand spelling even for matching or default tones.
    val tones = listOf("", "🏻", "🏼", "🏽", "🏾", "🏿")
    for ((left, a) in tones.withIndex()) {
      for ((right, b) in tones.withIndex()) {
        images["🫱$a\u200d🫲$b"] = -(left * 6 + right) - 1
      }
    }
  }

  // VS16 affects presentation on other devices. Leave it intact in the actual message.
  private fun normalize(symbol: String) = symbol.replace("\ufe0f", "")

  fun image(symbol: String) = images[normalize(symbol)]
}
