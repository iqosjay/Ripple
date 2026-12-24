package com.roy.android.ripple.modules.debug

internal class DebugTapCounter {
  private companion object {
    const val TAP_COUNT = 6
    const val WINDOW_MILLIS = 2_000L
  }

  private var firstTap = 0L
  private var taps = 0

  fun tap(nowMillis: Long): Boolean {
    // The reference uses one window starting at the first tap, not a sliding timeout.
    if (0 == taps || nowMillis < firstTap || WINDOW_MILLIS < nowMillis - firstTap) {
      firstTap = nowMillis
      taps = 0
    }
    if (TAP_COUNT != ++taps) {
      return false
    }
    reset()
    return true
  }

  fun reset() {
    taps = 0
  }
}
