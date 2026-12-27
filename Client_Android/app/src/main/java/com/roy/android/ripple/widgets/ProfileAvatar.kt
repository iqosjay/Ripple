package com.roy.android.ripple.widgets

import android.graphics.Rect
import android.graphics.RectF
import android.view.View
import androidx.core.view.isInvisible
import androidx.interpolator.view.animation.LinearOutSlowInInterpolator

internal class ProfileAvatar(val id: Int, private val root: View, val camera: View? = null, private val resolve: () -> AvatarView?) {
  val image get() = resolve()?.takeIf { it.transitionName == "avatar_$id" }
  var entered = false
  var returning: AvatarView.Origin? = null
    private set

  fun bounds(): RectF? {
    val image = image ?: return null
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
    returning = if (entered) { image?.origin(id) } else { null }
  }

  fun revealCamera(arrived: Boolean) {
    val badge = camera ?: return
    // A stopped profile has already restored the badge.
    if (!badge.isInvisible) {
      return
    }
    badge.isInvisible = false
    if (arrived && badge.isAttachedToWindow) {
      badge.run {
        scaleX = 0f
        scaleY = 0f
        animate().scaleX(1f).scaleY(1f).setDuration(160L).setInterpolator(LinearOutSlowInInterpolator()).start()
      }
    }
  }
}
