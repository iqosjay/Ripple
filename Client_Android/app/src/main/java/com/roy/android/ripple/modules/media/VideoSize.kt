package com.roy.android.ripple.modules.media

import kotlin.math.roundToInt

internal data class VideoSize(val width: Int, val height: Int)

internal fun videoSize(width: Int, height: Int, maxWidth: Int, maxHeight: Int, upscale: Boolean = true): VideoSize {
  require(0 < width && 0 < height && 0 < maxWidth && 0 < maxHeight)
  val fit = minOf(maxWidth.toFloat() / width, maxHeight.toFloat() / height)
  val scale = if (upscale) { fit } else { minOf(1f, fit) }
  return VideoSize((width * scale).roundToInt().coerceAtLeast(1), (height * scale).roundToInt().coerceAtLeast(1))
}
