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

internal class ArchivePull(private val slop: Int, density: Float) {
  val height = 72f * density
  private val threshold = 60f * density
  private val resetThreshold = 56f * density
  var offset = 0f
    private set
  var ready = false
    private set
  val progress get() = (offset / threshold).coerceAtMost(1f)

  // A small dead band keeps finger jitter from replaying the haptic and the reveal.
  fun drag(distance: Float): Boolean {
    val previous = ready
    offset = ((distance - slop) * .55f).coerceIn(0f, height)
    ready = if (ready) { resetThreshold <= offset } else { threshold <= offset }
    return previous != ready
  }

  fun release(allowed: Boolean): Boolean {
    val reveal = ready && allowed
    offset = 0f
    ready = false
    return reveal
  }
}
