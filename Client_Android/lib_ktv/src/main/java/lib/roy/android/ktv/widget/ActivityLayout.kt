package lib.roy.android.ktv.widget

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.content.Context
import android.os.Build
import android.util.AttributeSet
import android.view.View
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import lib.roy.android.ktv.base.VirtualActivity

class ActivityLayout(context: Context, attrs: AttributeSet?, style: Int, res: Int) : FrameLayout(context, attrs, style, res) {
  constructor(context: Context, attrs: AttributeSet?, style: Int) : this(context, attrs, style, 0)
  constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
  constructor(context: Context) : this(context, null)

  private data class Entry(val activity: VirtualActivity, val view: View)

  private val activities = mutableListOf<Entry>()
  private val easing = PathInterpolator(0f, 0f, 0.2f, 1f)
  private var pageMotion: ValueAnimator? = null
  private var started = false
  val routes: List<String> get() = activities.map { it.activity.route }
  val currentActivity: VirtualActivity? get() = activities.lastOrNull()?.activity

  // Return true when a custom transition takes the place of the default page motion.
  var onActivityChanged: ((VirtualActivity, Boolean) -> Boolean)? = null

  fun bind(root: VirtualActivity, restored: List<VirtualActivity>) {
    check(activities.isEmpty())
    push(root)
    restored.forEach(::push)
    onActivityChanged?.invoke(activities.last().activity, true)
  }

  fun start() {
    if (!started) {
      started = true
      activities.last().activity.start()
    }
  }

  fun stop() {
    if (started) {
      started = false
      pageMotion?.end()
      activities.last().activity.stop()
    }
  }

  override fun onDetachedFromWindow() {
    pageMotion?.end()
    super.onDetachedFromWindow()
  }

  fun close() {
    stop()
    activities.run {
      asReversed().forEach { it.activity.destroy() }
      clear()
    }
    removeAllViews()
  }

  fun onBackPressed(): Boolean = pop(activities.last().activity)

  // Ignore callbacks from a covered activity, including late results after navigation.
  internal fun present(source: VirtualActivity, activity: VirtualActivity) {
    if (started && source === activities.lastOrNull()?.activity) {
      push(activity)
    }
  }

  private fun push(activity: VirtualActivity) {
    pageMotion?.end()
    activities.lastOrNull()?.let {
      if (started) {
        it.activity.stop()
      }
      it.view.let { previous ->
        previous.clearFocus()
        previous.visibility = View.GONE
      }
    }
    val view = activity.attach(this)
    activities.add(Entry(activity, view))
    addView(view, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    if (started) {
      activity.start()
      val handled = onActivityChanged?.invoke(activity, true) ?: false
      if (!handled && canAnimatePage(activity)) {
        animatePage(view)
      }
    }
  }

  internal fun deferUntilTransitionEnds(source: VirtualActivity, action: () -> Unit): Boolean {
    val motion = pageMotion ?: return false
    if (!started || source !== currentActivity) {
      return false
    }
    motion.addListener(object : AnimatorListenerAdapter() {
      override fun onAnimationCancel(animation: Animator) {
        animation.removeListener(this)
      }

      override fun onAnimationEnd(animation: Animator) {
        if (started && source === currentActivity) {
          action()
        }
      }
    })
    return true
  }

  internal fun pop(source: VirtualActivity): Boolean {
    if (!started || 1 >= activities.size || source !== activities.last().activity) {
      return false
    }
    // Reverse an interrupted entrance from its current opacity and position.
    pageMotion?.cancel()
    val outgoing = activities.removeAt(activities.lastIndex)
    val view = outgoing.view
    outgoing.activity.stop()
    // Keep drawing the departing page without leaving it in the input or navigation hierarchy.
    startViewTransition(view)
    removeView(view)
    val previous = activities.last()
    previous.view.visibility = View.VISIBLE
    previous.activity.start()
    val handled = onActivityChanged?.invoke(previous.activity, false) ?: false
    fun complete() {
      endViewTransition(view)
      outgoing.activity.destroy()
    }
    if (!handled && canAnimatePage(previous.activity) && view.isLaidOut && 0f < view.alpha) {
      animatePage(view, previous.view, ::complete)
    } else {
      complete()
    }
    return true
  }

  private fun canAnimatePage(activity: VirtualActivity) = started && activity === currentActivity && isAttachedToWindow && isLaidOut && 0 < width &&
    (Build.VERSION_CODES.O > Build.VERSION.SDK_INT || ValueAnimator.areAnimatorsEnabled())

  private fun animatePage(view: View, revealed: View? = null, complete: () -> Unit = {}) {
    val forward = null == revealed
    val offset = width * if (View.LAYOUT_DIRECTION_RTL == layoutDirection) { -0.1f } else { 0.1f }
    val motion = if (forward) { ValueAnimator.ofFloat(0f, 1f) } else { ValueAnimator.ofFloat(view.alpha, 0f) }
    pageMotion = motion
    motion.run {
      duration = if (forward) { 220L } else { (220L * view.alpha).toLong() }
      interpolator = easing
      addUpdateListener {
        val alpha = it.animatedValue as Float
        view.let { page ->
          page.alpha = alpha
          page.translationX = offset * (1f - alpha)
        }
        // Some pages have transparent roots and rely on the stack's background.
        revealed?.alpha = 1f - alpha
      }
      addListener(object : AnimatorListenerAdapter() {
        override fun onAnimationEnd(animation: Animator) {
          if (pageMotion === animation) {
            pageMotion = null
            revealed?.alpha = 1f
            complete()
          }
        }
      })
      start()
    }
  }
}
