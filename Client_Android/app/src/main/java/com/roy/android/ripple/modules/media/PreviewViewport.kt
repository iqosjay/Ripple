package com.roy.android.ripple.modules.media

// Coordinates are local to the preview, even when the keyboard changes the available area.
internal class PreviewViewport {
  private var width = 0f
  private var height = 0f
  private var fittedWidth = 0f
  private var fittedHeight = 0f
  private var offsetX = 0f
  private var offsetY = 0f
  private var zoom = 1f
  val imageWidth get() = fittedWidth * zoom
  val imageHeight get() = fittedHeight * zoom
  val centerX get() = width / 2f + offsetX
  val centerY get() = height / 2f + offsetY

  fun fit(width: Int, height: Int, pictureWidth: Int, pictureHeight: Int) {
    this.width = width.toFloat()
    this.height = height.toFloat()
    val scale = minOf(this.width / pictureWidth, this.height / pictureHeight)
    fittedWidth = scale * pictureWidth
    fittedHeight = scale * pictureHeight
    move(0f, 0f)
  }

  fun reset() {
    zoom = 1f
    offsetX = 0f
    offsetY = 0f
  }

  fun scale(factor: Float, x: Float, y: Float) {
    val next = (zoom * factor).coerceIn(1f, 4f)
    val delta = next / zoom - 1f
    zoom = next
    // Keep the point between the fingers fixed unless an edge would enter the viewport.
    move((centerX - x) * delta, (centerY - y) * delta)
  }

  fun move(dx: Float, dy: Float) {
    val limitX = maxOf(0f, (imageWidth - width) / 2f)
    val limitY = maxOf(0f, (imageHeight - height) / 2f)
    offsetX = (offsetX + dx).coerceIn(-limitX, limitX)
    offsetY = (offsetY + dy).coerceIn(-limitY, limitY)
  }
}
