package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.RippleClient.ChatAction

/** Connection-local hints, independent of draft synchronization and message history. */
internal class ChatActions {
  data class Outgoing(val peer: Int, val kind: Int)
  data class Incoming(val kind: Int, val until: Long)

  private var requested: Outgoing? = null
  private var announced: Outgoing? = null
  private var refreshAt = 0L
  private var stopAt = 0L
  private val incoming = mutableMapOf<Int, Incoming>()

  fun change(peer: Int, kind: Int, now: Long): Boolean {
    if (1 >= peer || kind !in ChatAction.TYPING..ChatAction.VIDEO) {
      return false
    }
    val next = Outgoing(peer, kind)
    val changed = next != requested
    requested = next
    stopAt = if (ChatAction.TYPING == kind) { now + 4_000L } else { Long.MAX_VALUE }
    return changed
  }

  fun stop(peer: Int): Boolean {
    if (peer != requested?.peer) {
      return false
    }
    requested = null
    return true
  }

  // The link may have been busy sending media. Decide what is still relevant at dispatch time.
  fun take(now: Long): Outgoing? {
    if (now >= stopAt) {
      requested = null
    }
    val next = requested
    val previous = announced
    if (null != previous && previous.peer != next?.peer) {
      announced = null
      return Outgoing(previous.peer, ChatAction.IDLE)
    }
    if (null == next || next == previous && now < refreshAt) {
      return null
    }
    announced = next
    refreshAt = now + 3_000L
    return next
  }

  fun timeoutMs(limit: Int, now: Long): Int = when {
    requested != announced -> 0
    null == requested      -> limit
    else                   -> (minOf(stopAt, refreshAt) - now).coerceIn(0L, limit.toLong()).toInt()
  }

  fun receive(peer: Int, kind: Int, remainingMs: Int, now: Long) {
    incoming.remove(peer)
    if (ChatAction.IDLE != kind && 0 < remainingMs) {
      if (256 <= incoming.size) {
        incoming.remove(incoming.minBy { it.value.until }.key)
      }
      incoming[peer] = Incoming(kind, now + remainingMs)
    }
  }

  fun current(peer: Int, now: Long) = incoming[peer]?.takeIf { now < it.until }

  fun clear() {
    requested = null
    announced = null
    incoming.clear()
  }
}
