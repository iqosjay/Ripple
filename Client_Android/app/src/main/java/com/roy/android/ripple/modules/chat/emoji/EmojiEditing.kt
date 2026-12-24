package com.roy.android.ripple.modules.chat.emoji

import android.icu.text.BreakIterator
import android.text.Selection
import android.view.inputmethod.BaseInputConnection
import android.widget.EditText
import java.util.Locale

internal object EmojiEditing {
  private fun regional(point: Int) = point in 0x1f1e6..0x1f1ff

  // Older system grapheme tables predate many joined emoji, modifiers and tag flags.
  fun next(text: String, start: Int): Int {
    val first = text.codePointAt(start)
    var offset = start + Character.charCount(first)
    if (regional(first) && offset < text.length && regional(text.codePointAt(offset))) {
      offset += 2
    }
    while (offset < text.length) {
      val code = text.codePointAt(offset)
      when (code) {
        0xfe0e, 0xfe0f, 0x20e3                   -> ++offset
        in 0x1f3fb..0x1f3ff, in 0xe0020..0xe007f -> offset += 2
        0x200d                                   -> {
          ++offset
          if (offset < text.length) {
            offset += Character.charCount(text.codePointAt(offset))
          }
        }
        else                                     -> break
      }
    }
    return offset
  }

  fun replace(input: EditText, symbol: String) {
    if (!input.isEnabled) {
      return
    }
    val editable = input.text ?: return
    val text = editable.toString()
    val anchor = input.selectionStart.takeIf { 0 <= it } ?: text.length
    val cursor = input.selectionEnd.takeIf { 0 <= it } ?: anchor
    var start = minOf(anchor, cursor)
    var end = maxOf(anchor, cursor)
    if (symbol.isEmpty() && start == end) {
      if (0 == start) {
        return
      }
      start = BreakIterator.getCharacterInstance(Locale.ROOT).run {
        setText(text)
        preceding(start).coerceAtLeast(0)
      }
    }
    // Programmatic selections and older IMEs can put either endpoint inside a sequence.
    var index = 0
    while (index < end) {
      val limit = next(text, index)
      if (index < start && start < limit) {
        start = if (start == end) { limit } else { index }
      }
      if (end < limit) {
        end = limit
      }
      index = limit
    }
    input.beginBatchEdit()
    try {
      BaseInputConnection.removeComposingSpans(editable)
      val suffix = text.length - end
      editable.replace(start, end, symbol)
      Selection.setSelection(editable, (editable.length - suffix).coerceIn(0, editable.length))
    } finally {
      input.endBatchEdit()
    }
  }
}
