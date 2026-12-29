package com.roy.android.ripple.widgets

import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Paint
import android.text.SpannableString
import android.text.Spanned
import android.text.style.ReplacementSpan
import android.view.View
import android.view.animation.LinearInterpolator
import android.widget.TextView
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.sin

/** Animate the localized ellipsis without changing the measured width or rebinding the toolbar. */
internal class ActivityDots(
  private val label: TextView,
  private val animationsEnabled: () -> Boolean
) : ReplacementSpan(), View.OnAttachStateChangeListener {
  private var current: String? = null
  private var animator: ValueAnimator? = null
  private var phase = 0f

  init {
    label.addOnAttachStateChangeListener(this)
  }

  fun bind(activity: String?, fallback: CharSequence?) {
    if (null == activity || !activity.endsWith('…') || !animationsEnabled()) {
      clear()
      label.text = activity ?: fallback
    } else if (activity != current) {
      current = activity
      label.text = SpannableString(activity).apply {
        this.setSpan(this@ActivityDots, activity.lastIndex, activity.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
      }
      if (label.isAttachedToWindow) {
        start()
      }
    }
  }

  private fun start() {
    if (null == current || null != animator || !animationsEnabled()) {
      return
    }
    animator = ValueAnimator.ofFloat(0f, 1f).apply {
      this.duration = 1_100L
      this.repeatCount = ValueAnimator.INFINITE
      this.interpolator = LinearInterpolator()
      this.addUpdateListener {
        phase = it.animatedFraction
        label.invalidate()
      }
      this.start()
    }
  }

  private fun stop() {
    animator?.cancel()
    animator = null
  }

  fun clear() {
    stop()
    current = null
  }

  override fun onViewAttachedToWindow(v: View) = start()

  override fun onViewDetachedFromWindow(v: View) = stop()

  override fun getSize(paint: Paint, text: CharSequence, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int =
    ceil(paint.textSize * 1.1f).toInt()

  override fun draw(canvas: Canvas, text: CharSequence, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
    val size = paint.textSize
    val alpha = paint.alpha
    for (index in 0..2) {
      val lift = sin((phase - index * .14f) * 2 * PI).toFloat().coerceAtLeast(0f)
      paint.alpha = (alpha * (.5f + .5f * lift)).toInt()
      canvas.drawCircle(x + size * (.23f + .32f * index), y - size * (.12f + lift * .23f), size * .09f, paint)
    }
    paint.alpha = alpha
  }
}
