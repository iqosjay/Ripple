package com.roy.android.ripple.modules.chat.emoji

import android.animation.ValueAnimator
import android.view.View
import android.view.animation.LinearInterpolator
import androidx.core.animation.doOnEnd
import androidx.core.view.doOnPreDraw
import androidx.recyclerview.widget.RecyclerView

internal object EmojiPop {
  const val STEP_MS = 10L
  const val RISE_MS = 96L
  const val DURATION_MS = RISE_MS + 64L

  fun scale(elapsed: Long, index: Int): Float {
    val local = elapsed - STEP_MS * index
    if (0L >= local) {
      return 0f
    }
    if (RISE_MS >= local) {
      val t = local.toFloat() / RISE_MS
      return 1.2f * t * (2f - t)
    }
    if (DURATION_MS <= local) {
      return 1f
    }
    val t = (local - RISE_MS).toFloat() / (DURATION_MS - RISE_MS)
    return 1.2f - 0.2f * t * t * (3f - 2f * t)
  }
}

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
    val length = EmojiPop.STEP_MS * cells.lastIndex + EmojiPop.DURATION_MS
    val animation = ValueAnimator.ofFloat(0f, 1f)
    motion = animation
    animation.run {
      duration = length
      interpolator = LinearInterpolator()
      addUpdateListener { update((it.animatedFraction * length).toLong()) }
      doOnEnd { reset() }
      start()
    }
  }

  private fun update(elapsed: Long) {
    cells.forEachIndexed { index, holder ->
      val scale = EmojiPop.scale(elapsed, index)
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
