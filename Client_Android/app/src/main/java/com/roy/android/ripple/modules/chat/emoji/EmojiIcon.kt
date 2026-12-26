package com.roy.android.ripple.modules.chat.emoji

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View

/** A recycled cell always draws its current key, never an old decode result. */
internal class EmojiIcon(context: Context, attrs: AttributeSet?, style: Int, res: Int) : View(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private val bounds = RectF()
  private var symbol: String? = null
  private var key: Int? = null
  private var ready: (() -> Unit)? = null
  private val fallback by lazy(LazyThreadSafetyMode.NONE) {
    Paint(Paint.ANTI_ALIAS_FLAG).apply { this.textAlign = Paint.Align.CENTER }
  }

  fun bind(symbol: String?) {
    if (this.symbol == symbol) {
      return
    }
    release()
    this.symbol = symbol
    key = symbol?.let { EmojiCatalog.get(context).image(it) }
    if (isAttachedToWindow) {
      requestImage()
    }
    invalidate()
  }

  fun whenReady(callback: (() -> Unit)?) {
    val image = key
    ready = callback
    if (null != callback && (null == image || EmojiImages.failed(image) || null != EmojiImages.bitmap(image, this))) {
      imageChanged()
    }
  }

  fun imageChanged() {
    val callback = ready
    ready = null
    invalidate()
    callback?.invoke()
  }

  private fun requestImage() {
    key?.let { EmojiImages.bitmap(it, this) }
  }

  private fun release() {
    ready = null
    key?.let { EmojiImages.release(this, it) }
  }

  override fun onAttachedToWindow() {
    super.onAttachedToWindow()
    requestImage()
    invalidate()
  }

  override fun onDetachedFromWindow() {
    release()
    super.onDetachedFromWindow()
  }

  override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
    super.onSizeChanged(w, h, oldw, oldh)
    bounds.set(0f, 0f, w.toFloat(), h.toFloat())
  }

  override fun onDraw(canvas: Canvas) {
    val current = symbol ?: return
    val image = key
    if (null != image && !EmojiImages.failed(image)) {
      EmojiImages.draw(this, image, canvas, bounds)
    } else {
      fallback.run {
        textSize = bounds.height() * 0.8f
        canvas.drawText(current, bounds.centerX(), bounds.centerY() - (ascent() + descent()) / 2f, this)
      }
    }
  }
}
