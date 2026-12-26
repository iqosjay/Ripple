package com.roy.android.ripple.modules.chat.recording

// Keep direction decisions independent of layout changes or the motion of the recording button.
internal class RecordGesture {
  enum class Phase { IDLE, PENDING, HOLDING, LOCKED }
  enum class Result { NONE, TAP, SEND, CANCEL, LOCK }

  var phase = Phase.IDLE
    private set
  var left = 0f
    private set
  var up = 0f
    private set
  private var originX = 0f
  private var originY = 0f
  private var cancelDistance = 1f
  private var lockDistance = 1f

  fun down(x: Float, y: Float, cancelDistance: Float, lockDistance: Float) {
    originX = x
    originY = y
    this.cancelDistance = cancelDistance.coerceAtLeast(1f)
    this.lockDistance = lockDistance.coerceAtLeast(1f)
    left = 0f
    up = 0f
    phase = Phase.PENDING
  }

  fun hold() {
    if (Phase.PENDING == phase) {
      phase = Phase.HOLDING
    }
  }

  fun move(x: Float, y: Float): Result {
    if (Phase.PENDING != phase && Phase.HOLDING != phase) {
      return Result.NONE
    }
    left = ((originX - x) / cancelDistance).coerceIn(0f, 1f)
    up = ((originY - y) / lockDistance).coerceIn(0f, 1f)
    // A diagonal drag across both boundaries must never send or leave the mic running.
    if (1f <= left || (Phase.PENDING == phase && 1f <= up)) {
      reset()
      return Result.CANCEL
    }
    if (1f <= up && 0.5f > left) {
      phase = Phase.LOCKED
      return Result.LOCK
    }
    return Result.NONE
  }

  fun release(x: Float, y: Float): Result {
    val finalMotion = move(x, y)
    if (Result.NONE != finalMotion) {
      return finalMotion
    }
    val result = when (phase) {
      Phase.PENDING -> Result.TAP
      Phase.HOLDING -> Result.SEND
      Phase.LOCKED  -> Result.NONE
      Phase.IDLE    -> Result.NONE
    }
    if (Phase.LOCKED != phase) {
      reset()
    }
    return result
  }

  fun reset() {
    phase = Phase.IDLE
    left = 0f
    up = 0f
  }
}
