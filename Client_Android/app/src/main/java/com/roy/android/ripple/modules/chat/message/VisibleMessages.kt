package com.roy.android.ripple.modules.chat.message

import android.graphics.Rect
import android.view.ViewTreeObserver
import androidx.lifecycle.Lifecycle
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.modules.theme.themeHost

internal fun readableArea(shown: Int, bubble: Int, viewport: Int): Boolean =
  0 < shown && 0 < viewport && 0 < bubble && 2 * shown >= minOf(bubble, viewport)

// Prefetched rows and a date header peeking into view must not trigger receipts.
internal class VisibleMessages(
  private val list: RecyclerView,
  private val incoming: (Int) -> Boolean,
  private val uncovered: () -> Boolean,
  private val report: (Collection<Long>) -> Unit
) : ViewTreeObserver.OnPreDrawListener, ViewTreeObserver.OnWindowFocusChangeListener {
  private val host = list.context.themeHost()
  private val bounds = Rect()
  private var candidates = emptySet<Long>()
  private val confirm = Runnable {
    val current = visible()
    val stable = candidates.intersect(current)
    if (stable.isNotEmpty()) {
      report(stable)
    }
    observe(current)
  }

  fun start() {
    list.viewTreeObserver.let {
      it.addOnPreDrawListener(this)
      it.addOnWindowFocusChangeListener(this)
    }
    list.invalidate()
  }

  fun stop() {
    list.viewTreeObserver.let {
      it.removeOnPreDrawListener(this)
      it.removeOnWindowFocusChangeListener(this)
    }
    observe(emptySet())
  }

  fun reset() {
    observe(emptySet())
    list.invalidate()
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    if (hasFocus) {
      list.invalidate()
    } else {
      observe(emptySet())
    }
  }

  override fun onPreDraw(): Boolean {
    observe(visible())
    return true
  }

  private fun observe(next: Set<Long>) {
    if (next == candidates) {
      return
    }
    candidates = next
    list.removeCallbacks(confirm)
    if (next.isNotEmpty()) {
      list.postDelayed(confirm, 250L)
    }
  }

  private fun visible(): Set<Long> {
    if (!uncovered() || !list.isShown || !list.hasWindowFocus() || host.isFinishing || host.isDestroyed ||
      !host.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) ||
      list.hasPendingAdapterUpdates() || RecyclerView.SCROLL_STATE_IDLE != list.scrollState) {
      return emptySet()
    }
    val ids = linkedSetOf<Long>()
    for (index in 0 until list.childCount) {
      val holder = list.getChildViewHolder(list.getChildAt(index)) as? ChatMessageAdapter.Holder ?: continue
      val row = holder.row ?: continue
      if (!incoming(row.sender) || 0L >= row.id || row.isRead || RecyclerView.NO_POSITION == holder.bindingAdapterPosition ||
        ((row.isImage || row.isVideo) && null == holder.photo.drawable)) {
        continue
      }
      val bubble = holder.bubble
      if (bubble.getLocalVisibleRect(bounds) && readableArea(bounds.height(), bubble.height, list.height)) {
        ids.add(row.id)
      }
    }
    return ids
  }
}
