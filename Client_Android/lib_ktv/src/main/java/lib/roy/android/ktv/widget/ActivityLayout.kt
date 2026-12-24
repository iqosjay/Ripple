package lib.roy.android.ktv.widget

import android.content.Context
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
  private var started = false
  val routes: List<String> get() = activities.map { it.activity.route }
  val currentActivity: VirtualActivity? get() = activities.lastOrNull()?.activity
  var onActivityChanged: ((VirtualActivity, Boolean) -> Unit)? = null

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
      activities.last().activity.stop()
    }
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
      onActivityChanged?.invoke(activity, true)
      view.apply {
        this.translationX = this@ActivityLayout.width * 0.1f
        this.alpha = 0f
        this.animate().alpha(1f).translationX(0f).setDuration(220L).setInterpolator(PathInterpolator(0f, 0f, 0.2f, 1f)).start()
      }
    }
  }

  internal fun pop(source: VirtualActivity): Boolean {
    if (!started || 1 >= activities.size || source !== activities.last().activity) {
      return false
    }
    activities.removeAt(activities.lastIndex).let {
      it.activity.stop()
      removeView(it.view)
      it.activity.destroy()
    }
    activities.last().let {
      it.view.visibility = View.VISIBLE
      it.activity.start()
      onActivityChanged?.invoke(it.activity, false)
    }
    return true
  }
}
