package com.roy.android.ripple.modules.main

import kotlin.math.abs

internal enum class HomeGesture {
  WAIT, DRAWER, PULL, SCROLL, SWIPE;

  companion object {
    // Decide once, before RecyclerView or the drawer has started moving the content.
    fun resolve(towardEnd: Float, dy: Float, slop: Int): HomeGesture {
      val horizontal = abs(towardEnd)
      val vertical = abs(dy)
      return when {
        maxOf(horizontal, vertical) <= slop -> WAIT
        horizontal > vertical * 1.25f       -> if (0f < towardEnd) { DRAWER } else { SWIPE }
        dy > horizontal                     -> PULL
        else                                -> SCROLL
      }
    }
  }
}

internal class ArchivePull(private val slop: Int, private val density: Float) {
  val height = 72f * density
  private val threshold = 60f * density
  var offset = 0f
    private set
  val ready get() = threshold <= offset
  val progress get() = (offset / threshold).coerceAtMost(1f)

  fun drag(distance: Float) {
    offset = ((distance - slop) * .55f).coerceIn(0f, height)
  }

  fun release(allowed: Boolean): Boolean {
    val reveal = ready && allowed
    offset = 0f
    return reveal
  }
}
