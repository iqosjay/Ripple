package com.roy.android.ripple.modules.chat.emoji

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.text.NoCopySpan
import android.text.Spannable
import android.text.SpannableString
import android.text.Spanned
import android.text.style.ReplacementSpan
import android.text.style.UpdateAppearance
import android.widget.TextView
import androidx.appcompat.widget.AppCompatEditText
import androidx.core.widget.doAfterTextChanged
import java.lang.ref.WeakReference
import kotlin.math.roundToInt

internal object EmojiText {
  private object Repaint : UpdateAppearance, NoCopySpan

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
    release(view)
    if (null == EmojiCatalog.instance) {
      view.text = text
      return
    }
    val styled = SpannableString(text)
    decorate(view, styled)
    view.text = styled
  }

  fun release(view: TextView) {
    if (view.text is Spanned) {
      EmojiImages.release(view)
    }
  }

  fun refresh(view: TextView) {
    val text = view.text
    if (text is Spannable && text.nextSpanTransition(-1, text.length, Glyph::class.java) < text.length) {
      // Editor caches hardware display lists for editable and selectable text. Invalidating the
      // view alone can leave the first draw cached until the next keystroke or selection change.
      text.setSpan(Repaint, 0, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    } else {
      view.invalidate()
    }
  }

  private fun decorate(owner: TextView, text: Spannable) {
    if (text.isEmpty()) {
      return
    }
    val catalog = EmojiCatalog.instance ?: return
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
        val key = catalog.image(content.substring(start, end))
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
      val owner = host.get() ?: return
      if (EmojiImages.failed(key)) {
        canvas.drawText(text, start, end, x, y.toFloat(), paint)
        return
      }
      val size = getSize(paint, text, start, end, null).toFloat()
      val edge = y + paint.ascent()
      bounds.set(x, edge, x + size, edge + size)
      EmojiImages.draw(owner, key, canvas, bounds)
    }
  }
}
