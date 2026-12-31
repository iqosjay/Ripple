package com.roy.android.ripple.modules.chat

import com.roy.android.ripple.core.DeliveryReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.chat.message.Outbox
import com.roy.android.ripple.modules.storage.ChatHistory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// The core journal is authoritative. Android's search index, previews and visible rows are projections.
internal class DeliverySync(private val history: ChatHistory, private val outbox: Outbox) {
  private var awaiting = emptyList<DeliveryReply.Record>()
  private var checkedVersion = -1L

  suspend fun apply(
    reply: DeliveryReply,
    direct: DirectSync,
    refresh: HistoryRefresh,
    invalidate: (Map<Int, Set<Long>>) -> Unit
  ): Boolean {
    val changes = direct.withdrawals(reply)
    if (changes.isNotEmpty()) {
      history.removeDeleted(changes)
      changes.keys.forEach(refresh::invalidate)
      direct.withdraw(changes)
      invalidate(changes)
    }

    // On restart a previous process may already have committed the echo but not retired the operation.
    awaiting = reply.records.filter { DeliveryReply.SENT == it.state && null != it.row }
    checkedVersion = history.messageVersion
    val committed = if (awaiting.isEmpty()) { emptySet() } else { history.committed(awaiting) }
    val changed = outbox.restore(reply.records, committed, direct::removed)
    direct.restoreDeliveries(reply.records)
    return changed || changes.isNotEmpty()
  }

  suspend fun settle(link: RippleClient, direct: DirectSync, changed: () -> Unit): Int {
    if (awaiting.isNotEmpty() && checkedVersion != history.messageVersion) {
      checkedVersion = history.messageVersion
      val committed = history.committed(awaiting)
      if (committed.isNotEmpty() && outbox.restore(awaiting, committed, direct::removed)) {
        changed()
      }
    }
    val pending = outbox.pendingAcknowledgments()
    if (pending.isEmpty()) {
      return RippleClient.OK
    }
    val status = withContext(Dispatchers.IO) {
      for (operation in pending.values) {
        val result = link.acknowledgeDelivery(operation)
        if (RippleClient.OK != result) {
          return@withContext result
        }
      }
      RippleClient.OK
    }
    if (RippleClient.OK == status) {
      outbox.acknowledged(pending.keys)
      awaiting = awaiting.filterNot { it.row.clientId in pending }
    }
    return status
  }
}
