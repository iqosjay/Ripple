package com.roy.android.ripple.modules.chat.message

import com.roy.android.ripple.modules.chat.message.BotMarkdown.Style
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BotMarkdownTest {
  private val label = "【AI · Model】\n"

  private fun BotMarkdown.Body.parts(style: Style) = runs.filter { style == it.style }.map { text.substring(it.start, it.end) }

  @Test fun onlyTaggedRepliesInTheBotChatAreEligible() {
    val source = label + "**test**"
    assertTrue(BotMarkdown.isAnswer(1, 1, source))
    assertFalse(BotMarkdown.isAnswer(1, 6, source))
    assertFalse(BotMarkdown.isAnswer(6, 6, source))
    assertFalse(BotMarkdown.isAnswer(-1, 1, source))
    assertFalse(BotMarkdown.isAnswer(1, 1, "**echo**"))
  }

  @Test fun chineseEmphasisEmojiAndNestedListsKeepTheirOffsets() {
    val body = BotMarkdown.parse(label + "## **色彩** 🌊\n\n1. **主色**：按钮\n   * **第二层**\n   * _强调_\n2. 表面色")
    assertEquals(label + "色彩 🌊\n\n1. 主色：按钮\n• 第二层\n• 强调\n2. 表面色", body.text)
    assertEquals(listOf("色彩", "主色", "第二层"), body.parts(Style.BOLD))
    assertEquals(listOf("色彩 🌊"), body.parts(Style.HEADING))
    assertEquals(listOf("强调"), body.parts(Style.ITALIC))
    assertEquals(4, body.parts(Style.LIST).size)
  }

  @Test fun quotedCodeAndEscapesAreLiteral() {
    val body = BotMarkdown.parse(label + "> `**a**`\n\n```kt\nval n = 1\n```\n\n\\*word\\* &amp; text")
    assertEquals(listOf("**a**", "val n = 1"), body.parts(Style.CODE))
    assertEquals(listOf("**a**"), body.parts(Style.QUOTE))
    assertTrue(body.text.endsWith("*word* & text"))
    assertTrue(body.parts(Style.BOLD).isEmpty())
  }

  @Test fun linksShowTheirDestinationAndImagesStayOffline() {
    val body = BotMarkdown.parse(label + "[doc](https://example.test) ![image](https://example.test/img) [x](javascript:alert) <i>text</i>")
    assertEquals(label + "doc (https://example.test) image x <i>text</i>", body.text)
    assertEquals(listOf("doc (https://example.test)"), body.parts(Style.LINK))
  }

  @Test fun emptyOrOversizedFormattingFallsBackToTheOriginalText() {
    for (source in listOf(label, label + "[a]: https://example.test", label + "**x** ".repeat(1100), label + "> ".repeat(9000))) {
      val body = BotMarkdown.parse(source)
      assertEquals(source, body.text)
      assertTrue(body.runs.isEmpty())
    }
  }
}
