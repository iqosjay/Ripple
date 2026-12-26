package com.roy.android.ripple.widgets

import android.graphics.Rect
import android.graphics.RectF
import android.view.View

internal class ProfileAvatar(val id: Int, private val root: View, val image: AvatarView, val camera: View? = null) {
  var returning: RectF? = null
    private set

  fun bounds(): RectF? {
    val visible = Rect()
    if (!image.getLocalVisibleRect(visible) || visible.height() < image.height || 0 >= image.width) {
      return null
    }
    val origin = IntArray(2)
    image.getLocationInWindow(origin)
    // The activity is still sliding into place during its first layout.
    val left = origin[0] - root.translationX
    val top = origin[1].toFloat()
    return RectF(left, top, left + image.width, top + image.height)
  }

  fun captureReturn() {
    returning = if (image.isShown) { bounds() } else { null }
  }
}
