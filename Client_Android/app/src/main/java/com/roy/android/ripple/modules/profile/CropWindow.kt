package com.roy.android.ripple.modules.profile

import kotlin.math.roundToInt

// The crop lives in upright source pixels, independently of screen size and preview sampling.
internal class CropWindow(val width: Int, val height: Int) {
  private val full = minOf(width, height).toFloat()
  var side = full
    private set
  var x = width * .5f
    private set
  var y = height * .5f
    private set

  fun reset() {
    side = full
    x = width * .5f
    y = height * .5f
  }

  fun drag(dx: Float, dy: Float) {
    move(x - dx * side, y - dy * side)
  }

  fun zoom(factor: Float, focusX: Float, focusY: Float) {
    if (!factor.isFinite() || 0f >= factor) {
      return
    }
    val previous = side
    side = (side / factor).coerceIn(maxOf(1f, full / 8f), full)
    move(x + focusX * (previous - side), y + focusY * (previous - side))
  }

  private fun move(cx: Float, cy: Float) {
    val half = side * .5f
    x = cx.coerceIn(half, width - half)
    y = cy.coerceIn(half, height - half)
  }

  fun square(): Square {
    val size = side.roundToInt()
    val left = (x - side * .5f).roundToInt().coerceIn(0, width - size)
    val top = (y - side * .5f).roundToInt().coerceIn(0, height - size)
    return Square(left, top, size)
  }

  data class Square(val left: Int, val top: Int, val size: Int)
}
