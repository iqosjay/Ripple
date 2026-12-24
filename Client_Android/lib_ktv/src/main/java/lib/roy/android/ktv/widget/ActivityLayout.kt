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

  private data class Entry(val page: VirtualActivity, val view: View)

  private val pages = mutableListOf<Entry>()
  private var started = false
  val routes: List<String> get() = pages.map { it.page.route }
  val current: VirtualActivity? get() = pages.lastOrNull()?.page
  var onPageChanged: ((VirtualActivity, Boolean) -> Unit)? = null

  fun bind(root: VirtualActivity, restored: List<VirtualActivity>) {
    check(pages.isEmpty())
    push(root)
    restored.forEach(::push)
    onPageChanged?.invoke(pages.last().page, true)
  }

  fun start() {
    if (!started) {
      started = true
      pages.last().page.start()
    }
  }

  fun stop() {
    if (started) {
      started = false
      pages.last().page.stop()
    }
  }

  fun close() {
    stop()
    pages.run {
      asReversed().forEach { it.page.destroy() }
      clear()
    }
    removeAllViews()
  }

  fun onBackPressed(): Boolean = pop(pages.last().page)

  // Ignore callbacks from a covered page, including late results after navigation.
  internal fun present(source: VirtualActivity, page: VirtualActivity) {
    if (started && source === pages.lastOrNull()?.page) {
      push(page)
    }
  }

  private fun push(page: VirtualActivity) {
    pages.lastOrNull()?.let {
      if (started) {
        it.page.stop()
      }
      it.view.let { previous ->
        previous.clearFocus()
        previous.visibility = View.GONE
      }
    }
    val view = page.attach(this)
    pages.add(Entry(page, view))
    addView(view, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    if (started) {
      page.start()
      onPageChanged?.invoke(page, true)
      view.apply {
        this.translationX = this@ActivityLayout.width * 0.1f
        this.alpha = 0f
        this.animate().alpha(1f).translationX(0f).setDuration(220L).setInterpolator(PathInterpolator(0f, 0f, 0.2f, 1f)).start()
      }
    }
  }

  internal fun pop(source: VirtualActivity): Boolean {
    if (!started || 1 >= pages.size || source !== pages.last().page) {
      return false
    }
    pages.removeAt(pages.lastIndex).let {
      it.page.stop()
      removeView(it.view)
      it.page.destroy()
    }
    pages.last().let {
      it.view.visibility = View.VISIBLE
      it.page.start()
      onPageChanged?.invoke(it.page, false)
    }
    return true
  }
}
