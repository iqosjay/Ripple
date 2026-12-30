package com.roy.android.ripple.modules.notifications

internal data class InboxTip(
  val message: Long,
  val unread: Int,
  val incoming: Boolean,
  val muted: Boolean,
  val requests: Int = 0,
  val requestIds: Set<String> = emptySet()
)

// Establish a baseline on the first authenticated snapshot. A reconnect, receipt or avatar revision
// can replay the same tip, so the revision number alone must never generate a notification.
internal class InboxEvents {
  private var previous: Map<Int, InboxTip>? = null

  fun update(next: Map<Int, InboxTip>, foreground: Boolean, cancel: (Int) -> Unit, notify: (Int, Boolean) -> Unit) {
    val old = previous
    previous = next
    if (null == old) {
      return
    }
    for (key in old.keys - next.keys) {
      cancel(key)
    }
    for ((key, tip) in next) {
      val before = old[key]
      val newRequest = tip.requests > (before?.requests ?: 0) || tip.requestIds.any { it !in before?.requestIds.orEmpty() }
      when {
        tip.muted || (0 == tip.unread && 0 == tip.requests) -> cancel(key)
        foreground                                          -> continue
        newRequest                                          -> notify(key, true)
        tip.incoming && 0 < tip.unread &&
          tip.message > (before?.message ?: 0L)             -> notify(key, false)
      }
    }
  }
}
