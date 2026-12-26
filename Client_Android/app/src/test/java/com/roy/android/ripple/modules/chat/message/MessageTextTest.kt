package com.roy.android.ripple.modules.chat.message

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MessageTextTest {
  @Test
  fun normalizesWindowsPastesAndPreservesIntentionalBlankLines() {
    val text = MessageText.normalize("\r\n👩‍💻\r\n\r\n你好\n")
    assertEquals("\n👩‍💻\n\n你好\n", text)
    assertTrue(MessageText.valid(text))
    assertEquals(text, MessageText.normalize(text))
  }

  @Test
  fun appliesTheByteLimitAfterNormalization() {
    val full = MessageText.normalize("中".repeat(1365) + "\r\n")
    assertTrue(MessageText.valid(full))
    assertFalse(MessageText.valid(full + "a"))
    assertTrue(MessageText.valid("🫶".repeat(1024)))
    assertFalse(MessageText.valid("🫶".repeat(1024) + "\n"))
  }

  @Test
  fun rejectsEmptyMessagesAndUnsupportedControls() {
    for (text in listOf("", "\n \n", "\n\u00a0", "\r", "a\rb", "a\u0000", "a\t", "a\u007f", "a\u0085", "a\ud800")) {
      assertFalse(MessageText.valid(MessageText.normalize(text)))
    }
  }
}
