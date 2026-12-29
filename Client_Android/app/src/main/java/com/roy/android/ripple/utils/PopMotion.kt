package com.roy.android.ripple.utils

import android.animation.ValueAnimator
import android.view.animation.LinearInterpolator

internal object PopMotion {
  const val STEP_MS = 10L
  const val RISE_MS = 96L
  const val DURATION_MS = RISE_MS + 64L

  fun scale(elapsed: Long, index: Int, stepMs: Long = STEP_MS): Float {
    val local = elapsed - stepMs * index
    if (0L >= local) {
      return 0f
    }
    if (RISE_MS >= local) {
      val t = local.toFloat() / RISE_MS
      return 1.2f * t * (2f - t)
    }
    if (DURATION_MS <= local) {
      return 1f
    }
    val t = (local - RISE_MS).toFloat() / (DURATION_MS - RISE_MS)
    return 1.2f - 0.2f * t * t * (3f - 2f * t)
  }

  fun duration(count: Int, stepMs: Long = STEP_MS): Long {
    require(0 < count && 0L <= stepMs)
    return stepMs * (count - 1) + DURATION_MS
  }

  fun clock(count: Int, stepMs: Long = STEP_MS, draw: (Long) -> Unit): ValueAnimator {
    val length = duration(count, stepMs)
    return ValueAnimator.ofFloat(0f, 1f).apply {
      this.duration = length
      this.interpolator = LinearInterpolator()
      this.addUpdateListener { draw((it.animatedFraction * length).toLong()) }
    }
  }
}
