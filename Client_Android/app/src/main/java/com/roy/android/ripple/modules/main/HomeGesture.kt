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

// Compare against the finger's last turning point. List diffs, flings and overscroll never enter here.
internal class FloatingButtonDrag(private val slop: Int) {
  private var direction: HomeGesture? = null
  private var extreme = 0f

  fun begin() {
    direction = HomeGesture.WAIT
    extreme = 0f
  }

  fun cancel() {
    direction = null
  }

  fun move(dx: Float, dy: Float): Boolean? {
    if (HomeGesture.WAIT == direction) {
      direction = HomeGesture.resolve(dx, dy, slop)
      if (HomeGesture.SCROLL == direction && abs(dx) >= abs(dy)) {
        cancel()
      }
      if (HomeGesture.PULL == direction || HomeGesture.SCROLL == direction) {
        extreme = dy
        return 0f < dy
      }
    } else if (HomeGesture.SCROLL == direction) {
      extreme = minOf(extreme, dy)
      if (dy - extreme > slop) {
        direction = HomeGesture.PULL
        extreme = dy
        return true
      }
    } else if (HomeGesture.PULL == direction) {
      extreme = maxOf(extreme, dy)
      if (extreme - dy > slop) {
        direction = HomeGesture.SCROLL
        extreme = dy
        return false
      }
    }
    return null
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
