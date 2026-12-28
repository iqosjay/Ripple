package com.roy.android.ripple.modules.main

import android.animation.ValueAnimator
import android.content.Context
import android.view.View
import androidx.core.view.isInvisible
import androidx.core.animation.doOnEnd
import androidx.interpolator.view.animation.FastOutSlowInInterpolator
import com.roy.android.ripple.R
import com.roy.android.ripple.widgets.Actionbar
import com.roy.android.ripple.widgets.ActionbarState

// The window owns one live bar. Activities keep only their text, actions and search state.
internal class ActionbarHost(context: Context) {
  val bar = Actionbar(context).apply { this.id = R.id.bar }
  private var current: ActionbarState? = null
  private var animation: ValueAnimator? = null
  private var started = false

  fun show(state: ActionbarState, forward: Boolean): Boolean {
    finishAnimation()
    val previous = current
    current = state
    val origin = state.avatarOrigin
    state.avatarOrigin = null
    if (!started || null == previous || !bar.isLaidOut || !state.animated) {
      showCurrent(state)
      return false
    }
    val profile = ProfileTransition.create(bar, previous, state, forward, origin)
    val shared = null != profile
    val movingBarAvatar = true == profile?.usesBarAvatar
    bar.prepare(state, forward, movingBarAvatar)
    profile?.prepare()
    val motion = ValueAnimator.ofFloat(0f, 1f)
    animation = motion
    motion.run {
      duration = if (shared) { 280L } else { 220L }
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener {
        val progress = it.animatedFraction
        bar.progress(progress, movingBarAvatar)
        profile?.progress(progress)
      }
      doOnEnd {
        if (animation === motion) {
          animation = null
          profile?.finish()
          showCurrent(state)
        }
      }
      start()
    }
    return shared
  }

  private fun showCurrent(state: ActionbarState) {
    bar.run {
      show(state)
      if (started) {
        resumeInput()
      }
    }
  }

  private fun finishAnimation() {
    animation?.end()
    animation = null
  }

  fun start() {
    started = true
    bar.resumeInput()
  }

  fun stop() {
    started = false
    finishAnimation()
    bar.suspendInput()
  }

  fun reset() {
    stop()
    current = null
    bar.release()
  }
}
