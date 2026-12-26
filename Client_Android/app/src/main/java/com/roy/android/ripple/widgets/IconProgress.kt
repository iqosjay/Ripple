package com.roy.android.ripple.widgets

import android.animation.ValueAnimator
import android.view.animation.PathInterpolator
import kotlin.math.abs

internal class IconProgress(private val applyValue: (Float) -> Unit) {
  private var value = 0f
  private var target = 0f
  private val animator = ValueAnimator().apply {
    this.interpolator = PathInterpolator(0.4f, 0f, 0.2f, 1f)
    this.addUpdateListener {
      value = it.animatedValue as Float
      applyValue(value)
    }
  }

  fun change(active: Boolean, animate: Boolean) {
    val next = if (active) { 1f } else { 0f }
    if (next == target) {
      return
    }
    target = next
    animator.cancel()
    if (!animate) {
      finish()
      return
    }
    animator.run {
      setFloatValues(value, next)
      duration = (210 * abs(next - value)).toLong()
      start()
    }
  }

  fun finish() {
    animator.cancel()
    value = target
    applyValue(value)
  }
}
