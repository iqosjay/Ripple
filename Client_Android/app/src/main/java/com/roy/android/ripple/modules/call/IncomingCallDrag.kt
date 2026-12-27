package com.roy.android.ripple.modules.call

import kotlin.math.abs

// Only a release in the original lane confirms the action. Sliding back disarms it.
internal class IncomingCallDrag(private val distance: Float) {
  private var startX = 0f
  private var startY = 0f
  var tracking = false
    private set
  var progress = 0f
    private set
  val ready get() = tracking && 1f <= progress

  fun begin(x: Float, y: Float) {
    startX = x
    startY = y
    tracking = true
    progress = 0f
  }

  fun move(x: Float, y: Float) {
    if (!tracking || abs(x - startX) > distance) {
      cancel()
      return
    }
    progress = ((startY - y) / distance).coerceIn(0f, 1f)
  }

  fun release(x: Float, y: Float): Boolean {
    move(x, y)
    val confirmed = ready
    cancel()
    return confirmed
  }

  fun cancel() {
    tracking = false
    progress = 0f
  }
}
