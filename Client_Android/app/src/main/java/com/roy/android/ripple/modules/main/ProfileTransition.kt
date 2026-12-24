package com.roy.android.ripple.modules.main

import android.view.View
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.core.view.isInvisible
import com.roy.android.ripple.widgets.Actionbar
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.ProfileAvatar

internal class ProfileTransition private constructor(
  private val bar: Actionbar,
  private val body: View,
  private val profile: ProfileAvatar,
  private val forward: Boolean
) {
  companion object {
    fun create(bar: Actionbar, previous: ActionbarState, next: ActionbarState, forward: Boolean): ProfileTransition? {
      val chat = if (forward) { previous } else { next }
      val profile = (if (forward) { next } else { previous }).profileAvatar ?: return null
      val body = chat.privateChatBody ?: return null
      if (profile.id != chat.avatar?.id || !forward && null == profile.returning) {
        return null
      }
      return ProfileTransition(bar, body, profile, forward)
    }
  }

  private var layout: OneShotPreDrawListener? = null
  private var offsetX = 0f
  private var offsetY = 0f
  private var scaleChange = 0f
  private var ready = false

  fun prepare() {
    bar.avatar.isInvisible = false
    if (forward) {
      profile.image.isInvisible = true
    }
    layout = bar.doOnPreDraw {
      layout = null
      val bounds = if (forward) { profile.bounds() } else { profile.returning }
      val avatar = bar.avatar
      if (null == bounds || 0 >= avatar.width) {
        finish()
        return@doOnPreDraw
      }
      val origin = IntArray(2)
      avatar.getLocationInWindow(origin)
      offsetX = bounds.centerX() - origin[0] - avatar.width / 2f
      offsetY = bounds.centerY() - origin[1] - avatar.height / 2f
      scaleChange = bounds.width() / avatar.width - 1f
      ready = true
      progress(0f)
    }
  }

  fun progress(fraction: Float) {
    if (!ready) {
      return
    }
    val distance = if (forward) { fraction } else { 1f - fraction }
    bar.profileTitleProgress(forward, distance)
    if (!forward) {
      // Keep the chat banner out of the avatar's return path.
      body.alpha = (1f - distance / .25f).coerceIn(0f, 1f)
    }
    bar.avatar.let {
      it.translationX = offsetX * distance
      it.translationY = offsetY * distance
      it.scaleX = 1f + scaleChange * distance
      it.scaleY = it.scaleX
    }
  }

  fun finish() {
    layout?.removeListener()
    layout = null
    ready = false
    if (forward) {
      profile.image.isInvisible = false
    } else {
      body.alpha = 1f
    }
    bar.avatar.let {
      it.translationX = 0f
      it.translationY = 0f
      it.scaleX = 1f
      it.scaleY = 1f
      it.isInvisible = forward
    }
  }
}
