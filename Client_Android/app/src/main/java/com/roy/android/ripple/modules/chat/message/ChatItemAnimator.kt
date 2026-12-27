package com.roy.android.ripple.modules.chat.message

import androidx.core.view.doOnPreDraw
import androidx.recyclerview.widget.DefaultItemAnimator
import androidx.recyclerview.widget.RecyclerView

internal class ChatItemAnimator : DefaultItemAnimator() {
  private var first = Int.MAX_VALUE
  private var distance = 0
  private var jumping = false

  init {
    supportsChangeAnimations = false
    removeDuration = 110L
    moveDuration = 150L
  }

  fun arriving(list: RecyclerView, position: Int) {
    first = minOf(first, position)
    list.doOnPreDraw {
      first = Int.MAX_VALUE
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
    if (jumping || null == list || holder.bindingAdapterPosition < first) {
      // Opening a conversation, restoring a bookmark and paging must never replay history.
      dispatchAddFinished(holder)
      return false
    }
    if (0 == distance) {
      val manager = list.layoutManager
      val top = manager?.findViewByPosition(first)?.top ?: view.top
      val previous = manager?.findViewByPosition(first - 1)
      val edge = if (null == previous) { list.height } else { maxOf(list.height, previous.bottom + previous.translationY.toInt()) }
      distance = (edge - top).coerceAtLeast(1)
    }
    // A move sets the initial offset before drawing and shares the existing rows' timing.
    // One offset per batch keeps consecutive bubbles apart even when their heights differ.
    return super.animateMove(holder, view.left, view.top + distance, view.left, view.top)
  }
}
