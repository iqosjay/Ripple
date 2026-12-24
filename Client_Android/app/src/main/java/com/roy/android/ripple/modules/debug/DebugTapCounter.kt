package com.roy.android.ripple.modules.debug

internal class DebugTapCounter {
  private companion object {
    const val TAP_COUNT = 5
    const val WINDOW_MILLIS = 1_200L
  }

  private val taps = ArrayDeque<Long>(TAP_COUNT)

  fun tap(nowMillis: Long): Boolean {
    if (taps.isNotEmpty() && nowMillis < taps.last()) {
      reset()
    }
    // A late tap can still complete a gesture that started with a more recent tap.
    while (taps.isNotEmpty() && nowMillis - taps.first() !in 0L..WINDOW_MILLIS) {
      taps.removeFirst()
    }
    taps.addLast(nowMillis)
    if (TAP_COUNT != taps.size) {
      return false
    }
    reset()
    return true
  }

  fun reset() {
    taps.clear()
  }
}
