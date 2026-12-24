package com.roy.android.ripple.modules.chat.emoji

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.text.Spannable
import android.text.SpannableString
import android.text.Spanned
import android.text.style.ReplacementSpan
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.graphics.withScale
import androidx.core.widget.doAfterTextChanged
import java.lang.ref.WeakReference
import kotlin.math.roundToInt

internal object EmojiText {
  fun attach(input: AppCompatEditText) {
    // Two replacement spans over the same characters can give the IME different cursor positions.
    input.let { field ->
      field.isEmojiCompatEnabled = false
      field.text?.let { decorate(field, it) }
      field.doAfterTextChanged { text ->
        if (null != text) {
          decorate(field, text)
        }
      }
    }
  }

  fun show(view: TextView, text: CharSequence) {
    val styled = SpannableString(text)
    decorate(view, styled)
    view.text = styled
  }

  private fun decorate(owner: TextView, text: Spannable) {
    if (text.isEmpty()) {
      return
    }
    // Keep unaffected glyphs and never clear the IME's selection or composing spans.
    val spans = text.getSpans(0, text.length, Glyph::class.java)
    val previous = if (spans.isEmpty()) {
      null
    } else {
      spans.associateByTo(HashMap<Int, Glyph>()) { text.getSpanStart(it) }
    }
    val content = text.toString()
    var start = 0
    while (start < content.length) {
      val end = EmojiEditing.next(content, start)
      if ('\u00a9' <= content[start] || 1 < end - start) {
        val key = EmojiCatalog.get(owner.context).image(content.substring(start, end))
        if (null != key) {
          val glyph = previous?.remove(start)
          if (null == glyph || !glyph.matches(owner, key) || end != text.getSpanEnd(glyph)) {
            glyph?.let { text.removeSpan(it) }
            text.setSpan(Glyph(owner, key), start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
          }
        }
      }
      start = end
    }
    previous?.values?.forEach { text.removeSpan(it) }
  }

  private class Glyph(owner: TextView, private val key: Int) : ReplacementSpan() {
    private val host = WeakReference(owner)
    private val bounds = RectF()

    fun matches(owner: TextView, image: Int) = host.get() === owner && key == image

    override fun getSize(paint: Paint, text: CharSequence, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int {
      if (null != fm) {
        paint.getFontMetricsInt(fm)
      }
      return (paint.descent() - paint.ascent()).roundToInt()
    }

    override fun draw(canvas: Canvas, text: CharSequence, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
      val bitmap = host.get()?.let { EmojiImages.bitmap(key, it) }
      if (null == bitmap) {
        canvas.drawText(text, start, end, x, y.toFloat(), paint)
        return
      }
      val size = getSize(paint, text, start, end, null).toFloat()
      val edge = y + paint.ascent()
      bounds.set(x, edge, x + size, edge + size)
      if (EmojiCatalog.MIRRORED <= key) {
        canvas.withScale(-1f, 1f, bounds.centerX(), bounds.centerY()) {
          drawBitmap(bitmap, null, bounds, paint)
        }
      } else {
        canvas.drawBitmap(bitmap, null, bounds, paint)
      }
    }
  }
}
