package com.roy.android.ripple.modules.media

// A seek pauses the decoder, but does not change the user's play/pause choice.
internal class VideoTimeline(val duration: Int) {
  var playing = true
    private set
  var finished = false
    private set
  var dragging = false
    private set
  private var seeking: Int? = null
  private var queued: Int? = null
  val busy get() = dragging || null != seeking
  val shouldPlay get() = playing && !busy

  fun toggle(): Int? {
    playing = !playing
    return if (finished && playing) { seek(0) } else { null }
  }

  fun pause() {
    playing = false
  }

  fun complete() {
    if (!busy) {
      playing = false
      finished = true
    }
  }

  fun startDrag() {
    dragging = true
  }

  // MediaPlayer's seek callback carries no request ID. Serialize seeks and coalesce rapid edits.
  fun seek(position: Int): Int? {
    dragging = false
    finished = false
    val target = position.coerceIn(0, duration)
    if (null != seeking) {
      queued = target
      return null
    }
    seeking = target
    return target
  }

  fun seekComplete(): Int? {
    val next = queued?.takeUnless { it == seeking }
    queued = null
    seeking = next
    return next
  }
}
