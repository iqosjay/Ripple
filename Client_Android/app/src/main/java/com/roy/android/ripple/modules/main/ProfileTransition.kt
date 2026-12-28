package com.roy.android.ripple.modules.main

import android.widget.FrameLayout
import androidx.core.view.OneShotPreDrawListener
import androidx.core.view.doOnPreDraw
import androidx.core.view.isInvisible
import com.roy.android.ripple.widgets.Actionbar
import com.roy.android.ripple.widgets.ActionbarState
import com.roy.android.ripple.widgets.AvatarView
import com.roy.android.ripple.widgets.ProfileAvatar

internal class ProfileTransition private constructor(
  private val bar: Actionbar,
  private val source: ActionbarState,
  private val origin: AvatarView.Origin?,
  private val profile: ProfileAvatar,
  private val forward: Boolean
) {
  companion object {
    fun create(bar: Actionbar, previous: ActionbarState, next: ActionbarState, forward: Boolean, origin: AvatarView.Origin?): ProfileTransition? {
      val source = if (forward) { previous } else { next }
      val profile = (if (forward) { next } else { previous }).profileAvatar ?: return null
      if (!forward && null == profile.returning) {
        return null
      }
      // Reject a missing row before ActivityLayout decides whether to animate the ordinary pop.
      val row = when {
        forward                                                       -> origin
        null != source.chatBody && source.avatar?.id == profile.id    -> null
        else                                                          -> source.findReturnAvatar?.invoke(profile.id)?.origin(profile.id) ?: return null
      }
      if (profile.id != (row?.id ?: source.avatar?.id)) {
        return null
      }
      return ProfileTransition(bar, source, row, profile, forward)
    }
  }

  // A group chat already has its own top-bar portrait. Keep it bound to the group
  // while a separate view travels between a message footer and a member profile.
  val usesBarAvatar = null == origin || null == source.avatar
  private val moving = if (usesBarAvatar) { bar.avatar } else { AvatarView(bar.context) }
  private var layout: OneShotPreDrawListener? = null
  private var destination: AvatarView? = null
  private var startX = 0f
  private var startY = 0f
  private var startScale = 1f
  private var offsetX = 0f
  private var offsetY = 0f
  private var scaleChange = 0f
  private var ready = false

  fun prepare() {
    if (!usesBarAvatar) {
      bar.addView(moving, FrameLayout.LayoutParams(bar.avatar.layoutParams as FrameLayout.LayoutParams))
    }
    if (null != origin) {
      val content = if (forward) { origin } else { profile.returning ?: origin }
      moving.bind(content.id, content.nickname, content.photo)
    }
    moving.isInvisible = false
    layout = bar.doOnPreDraw {
      layout = null
      val bounds = if (forward) { profile.bounds() } else { profile.returning?.bounds }
      val avatar = moving
      if (null == bounds || 0 >= avatar.width) {
        finish()
        return@doOnPreDraw
      }
      // Resolve again after layout. A diff may have moved or recycled the original holder.
      val row = if (!forward && null != origin) { source.findReturnAvatar?.invoke(profile.id) } else { null }
      val start = if (forward) { origin } else { row?.origin(profile.id) }
      if (null != origin && null == start) {
        finish()
        return@doOnPreDraw
      }
      destination = if (forward) { profile.image } else { row }
      if (forward) {
        destination?.isInvisible = true
        profile.entered = true
        profile.camera?.isInvisible = true
      } else {
        // A rapid repeat tap still needs the row's geometry before the host finishes this return.
        destination?.alpha = 0f
      }
      val location = IntArray(2)
      avatar.getLocationInWindow(location)
      val centerX = location[0] + avatar.width / 2f
      val centerY = location[1] + avatar.height / 2f
      start?.bounds?.let {
        startX = it.centerX() - centerX
        startY = it.centerY() - centerY
        startScale = it.width() / avatar.width
      }
      offsetX = bounds.centerX() - centerX - startX
      offsetY = bounds.centerY() - centerY - startY
      scaleChange = bounds.width() / avatar.width - startScale
      ready = true
      progress(0f)
    }
  }

  fun progress(fraction: Float) {
    if (!ready) {
      return
    }
    val distance = if (forward) { fraction } else { 1f - fraction }
    if (null == origin) {
      bar.profileTitleProgress(forward, distance)
    }
    if (!forward && null == origin) {
      // Keep the chat banner out of the avatar's return path.
      source.chatBody?.alpha = (1f - distance / .25f).coerceIn(0f, 1f)
    }
    moving.let {
      it.translationX = startX + offsetX * distance
      it.translationY = startY + offsetY * distance
      it.scaleX = startScale + scaleChange * distance
      it.scaleY = it.scaleX
    }
  }

  fun finish() {
    layout?.removeListener()
    layout = null
    if (forward) {
      destination?.isInvisible = false
      profile.revealCamera(ready)
    } else {
      destination?.alpha = 1f
      source.chatBody?.alpha = 1f
    }
    destination = null
    ready = false
    if (!usesBarAvatar) {
      bar.removeView(moving)
      return
    }
    moving.let {
      it.translationX = 0f
      it.translationY = 0f
      it.scaleX = 1f
      it.scaleY = 1f
      it.isInvisible = forward || null != origin
    }
  }
}
