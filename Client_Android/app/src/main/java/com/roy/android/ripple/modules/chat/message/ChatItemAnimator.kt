package com.roy.android.ripple.modules.chat.message

import androidx.core.view.doOnPreDraw
import androidx.recyclerview.widget.DefaultItemAnimator
import androidx.recyclerview.widget.RecyclerView

internal class ChatItemAnimator : DefaultItemAnimator() {
  private var arrivals = 0
  private var distance = 0
  private var jumping = false

  init {
    supportsChangeAnimations = false
    removeDuration = 110L
    moveDuration = 150L
  }

  fun arriving(list: RecyclerView, count: Int) {
    arrivals = maxOf(arrivals, count)
    list.doOnPreDraw {
      arrivals = 0
      distance = 0
    }
  }

  // A jump from history has no continuous on-screen path for the previously visible holders.
  fun jumpToEnd(list: RecyclerView) {
    endAnimations()
    jumping = true
    list.doOnPreDraw { jumping = false }
  }

  override fun animateMove(holder: RecyclerView.ViewHolder, fromX: Int, fromY: Int, toX: Int, toY: Int): Boolean {
    if (jumping) {
      dispatchMoveFinished(holder)
      return false
    }
    return super.animateMove(holder, fromX, fromY, toX, toY)
  }

  override fun animateAdd(holder: RecyclerView.ViewHolder): Boolean {
    val view = holder.itemView
    val list = view.parent as? RecyclerView
    if (jumping || null == list || holder.bindingAdapterPosition !in 0 until arrivals) {
      // Opening a conversation, restoring a bookmark and paging must never replay history.
      dispatchAddFinished(holder)
      return false
    }
    if (0 == distance) {
      val manager = list.layoutManager
      val top = manager?.findViewByPosition(arrivals - 1)?.top ?: view.top
      val previous = manager?.findViewByPosition(arrivals)
      val edge = if (null == previous) { list.height } else { maxOf(list.height, previous.bottom + previous.translationY.toInt()) }
      distance = (edge - top).coerceAtLeast(1)
    }
    // A move sets the initial offset before drawing and shares the existing rows' timing.
    // One offset per batch keeps consecutive bubbles apart even when their heights differ.
    return super.animateMove(holder, view.left, view.top + distance, view.left, view.top)
  }
}
