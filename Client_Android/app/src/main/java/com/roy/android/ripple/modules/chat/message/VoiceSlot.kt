package com.roy.android.ripple.modules.chat.message

// The waveform and SeekBar occupy the same space. Neither elapsed time nor playback state
// participates in measurement, so a bottom-anchored conversation never has to move.
internal data class VoiceSlot(val label: Int, val track: Int, val width: Int)

internal fun voiceSlot(available: Int, label: Int, receipt: Int, gap: Int, target: Int, preferred: Int): VoiceSlot {
  val overhead = gap + if (0 < receipt) { receipt + gap } else { 0 }
  val space = maxOf(0, available - overhead)
  val minimum = minOf(target, space / 2)
  val text = label.coerceIn(minimum, space - minimum)
  val track = minOf(space - text, preferred)
  return VoiceSlot(text, track, minOf(available, text + track + overhead))
}
