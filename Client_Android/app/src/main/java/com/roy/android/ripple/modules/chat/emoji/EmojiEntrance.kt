package com.roy.android.ripple.modules.chat.emoji

import android.animation.ValueAnimator
import android.view.View
import androidx.core.animation.doOnEnd
import androidx.core.view.doOnPreDraw
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.utils.PopMotion

// One clock keeps the first visible cells in reading order even if their bitmaps finish out of order.
internal class EmojiEntrance(private val grid: RecyclerView) : RecyclerView.OnChildAttachStateChangeListener {
  private var cells = emptyList<EmojiAdapter.Holder>()
  private var motion: ValueAnimator? = null
  private var finished = false

  fun start() {
    grid.doOnPreDraw {
      if (finished || !grid.isShown || 0 == grid.childCount) {
        return@doOnPreDraw
      }
      cells = (0 until grid.childCount).map { grid.getChildAt(it) }
        .filter { 0 < it.bottom && grid.height > it.top }
        .sortedWith(compareBy<View> { it.top }.thenBy { it.left })
        .map { grid.getChildViewHolder(it) as EmojiAdapter.Holder }
      if (cells.isEmpty()) {
        return@doOnPreDraw
      }
      grid.addOnChildAttachStateChangeListener(this)
      update(0L)
      var remaining = cells.size
      for (cell in cells) {
        cell.icon.whenReady {
          if (0 == --remaining && !finished) {
            animate()
          }
        }
      }
    }
  }

  private fun animate() {
    val animation = PopMotion.clock(cells.size, draw = ::update)
    motion = animation
    animation.doOnEnd { reset() }
    animation.start()
  }

  private fun update(elapsed: Long) {
    cells.forEachIndexed { index, holder ->
      val scale = PopMotion.scale(elapsed, index)
      holder.icon.let {
        it.scaleX = scale
        it.scaleY = scale
      }
      holder.marker.alpha = scale.coerceAtMost(1f)
    }
  }

  override fun onChildViewAttachedToWindow(view: View) {}

  override fun onChildViewDetachedFromWindow(view: View) = finish()

  fun finish() {
    if (null != motion) {
      motion?.cancel()
    } else if (!finished) {
      reset()
    }
  }

  private fun reset() {
    finished = true
    grid.removeOnChildAttachStateChangeListener(this)
    motion = null
    for (cell in cells) {
      cell.icon.let {
        it.whenReady(null)
        it.scaleX = 1f
        it.scaleY = 1f
      }
      cell.marker.alpha = 1f
    }
    cells = emptyList()
  }
}
