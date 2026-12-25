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
    if (!started || null == previous || !bar.isLaidOut || !state.animated) {
      showCurrent(state)
      return false
    }
    val profile = ProfileTransition.create(bar, previous, state, forward)
    val listActivity = if (forward) { previous } else { state }
    val chatActivity = if (forward) { state } else { previous }
    val candidate = listActivity.rowAvatar?.invoke()?.takeIf { it.isLaidOut && null != chatActivity.avatar }
    bar.prepare(state, forward, null != profile || null != candidate)
    profile?.prepare()
    val avatar = bar.avatar
    val row = candidate?.takeIf { it.transitionName == avatar.transitionName }
    val start = IntArray(2)
    val end = IntArray(2)
    if (null != row) {
      row.getLocationInWindow(start)
      avatar.getLocationInWindow(end)
      row.isInvisible = true
      avatar.visibility = View.VISIBLE
    }
    val shared = null != row || null != profile
    val motion = ValueAnimator.ofFloat(0f, 1f)
    animation = motion
    motion.run {
      duration = if (shared) { 280L } else { 220L }
      interpolator = FastOutSlowInInterpolator()
      addUpdateListener {
        val progress = it.animatedFraction
        bar.progress(progress, shared)
        profile?.progress(progress)
        if (null != row) {
          // Track both centers in window coordinates, including insets and the list scroll offset.
          val distance = if (forward) { 1f - progress } else { progress }
          val offset = (row.width - avatar.width) / 2f
          avatar.let { image ->
            image.translationX = (start[0] - end[0] + offset) * distance
            image.translationY = (start[1] - end[1] + offset) * distance
            image.scaleX = 1f + distance * (row.width.toFloat() / image.width - 1f)
            image.scaleY = image.scaleX
          }
        }
      }
      doOnEnd {
        if (animation === motion) {
          animation = null
          profile?.finish()
          if (null != row) {
            row.isInvisible = false
            avatar.let {
              it.translationX = 0f
              it.translationY = 0f
              it.scaleX = 1f
              it.scaleY = 1f
              it.isInvisible = null == state.avatar
            }
          }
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
