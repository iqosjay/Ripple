package com.roy.android.ripple.modules.chat.message

import android.graphics.Typeface
import android.text.SpannableString
import android.text.Spanned
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.text.style.LeadingMarginSpan
import android.text.style.QuoteSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.text.style.TypefaceSpan
import android.util.LruCache
import android.widget.TextView
import com.roy.android.ripple.modules.chat.message.BotMarkdown.Style
import com.roy.android.ripple.modules.theme.RipplePalette
import com.roy.android.ripple.utils.dpi
import kotlin.math.roundToInt

// Cache only immutable text and offsets. Emoji glyphs belong to a particular TextView and colors to its theme.
internal class BotReplyText : LruCache<String, BotMarkdown.Body>(32) {
  override fun create(key: String) = BotMarkdown.parse(key)

  fun format(view: TextView, colors: RipplePalette, source: String): CharSequence {
    val body = get(source) ?: return source
    val text = SpannableString(body.text)
    for (run in body.runs) {
      fun span(value: Any) {
        text.setSpan(value, run.start, run.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
      }
      when (run.style) {
        Style.LABEL   -> {
          span(ForegroundColorSpan(colors.primary))
          span(RelativeSizeSpan(0.875f))
          span(StyleSpan(Typeface.BOLD))
        }
        Style.HEADING -> {
          span(StyleSpan(Typeface.BOLD))
          span(RelativeSizeSpan(when (run.value) {
            1    -> 1.375f
            2    -> 1.25f
            else -> 1.125f
          }))
        }
        Style.BOLD    -> span(StyleSpan(Typeface.BOLD))
        Style.ITALIC  -> span(StyleSpan(Typeface.ITALIC))
        Style.CODE    -> {
          span(TypefaceSpan("monospace"))
          span(RelativeSizeSpan(0.9f))
          span(BackgroundColorSpan(colors.containerHigh))
        }
        Style.QUOTE   -> {
          span(QuoteSpan(colors.primary))
          span(LeadingMarginSpan.Standard(8.dpi))
        }
        Style.LIST    -> {
          val end = run.start + run.value
          val width = view.paint.measureText(body.text, run.start, end).roundToInt().coerceAtMost(40.dpi)
          val next = body.text.indexOf('\n', end)
          if (next in end until run.end - 1) {
            // TextView restarts its first-line margin at every newline, including nested bullets.
            text.setSpan(LeadingMarginSpan.Standard(0, width), run.start, next, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            text.setSpan(LeadingMarginSpan.Standard(width), next + 1, run.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
          } else {
            span(LeadingMarginSpan.Standard(0, width))
          }
          text.setSpan(ForegroundColorSpan(colors.primary), run.start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        Style.LINK    -> span(ForegroundColorSpan(colors.primary))
        Style.GAP     -> span(RelativeSizeSpan(0.45f))
      }
    }
    return text
  }
}
