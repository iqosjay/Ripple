package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.DemoClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal class ContactSync(private val wake: () -> Unit, private val changed: () -> Unit) {
  private class Command(val method: Int, val id: Long, val accept: Boolean = false, val key: ByteArray = newOperationId())

  private var command: Command? = null
  private var visible = false
  private var refreshAt = 0L
  var contacts: List<ContactReply.Contact> = emptyList()
    private set
  var status = 0
    private set

  val busy get() = null != command

  fun show(active: Boolean) {
    visible = active
    if (active) {
      refreshAt = 0
      status = 0
      wake()
    }
  }

  fun request(id: Int) {
    if (0 < id && !busy) {
      command = Command(ContactReply.REQUEST, id.toLong())
      status = 0
      changed()
      wake()
    }
  }

  fun decide(record: ContactReply.Contact, accept: Boolean) {
    if (!busy && record.pending && record.incoming && contacts.any { it.applicationId == record.applicationId && it.pending }) {
      command = Command(ContactReply.DECIDE, record.applicationId, accept)
      status = 0
      changed()
      wake()
    }
  }

  suspend fun synchronize(link: DemoClient): Int {
    val action = command
    if (null != action) {
      val result = withContext(Dispatchers.IO) { link.contacts(action.method, action.id, action.key, action.accept) }
      when (result.status) {
        DemoClient.IO_ERROR, DemoClient.TIMEOUT, DemoClient.TLS_ERROR,
        DemoClient.PROTOCOL_ERROR, DemoClient.REJECTED -> return result.status
      }
      command = null
      refreshAt = 0
      status = when (result.status) {
        DemoClient.OK           -> if (ContactReply.REQUEST == action.method) { R.string.contact_sent } else { 0 }
        DemoClient.NOT_FOUND    -> R.string.contact_not_found
        DemoClient.UNSUPPORTED  -> R.string.contact_unsupported
        DemoClient.RATE_LIMITED -> R.string.login_throttled
        else                    -> R.string.contact_failed
      }
      changed()
    }
    if (!visible || SystemClock.elapsedRealtime() < refreshAt) {
      return DemoClient.OK
    }
    val result = withContext(Dispatchers.IO) { link.contacts(ContactReply.LIST, 0, byteArrayOf(), false) }
    refreshAt = SystemClock.elapsedRealtime() + 15_000
    when (result.status) {
      DemoClient.OK          -> {
        contacts = result.entries.sortedByDescending { it.pending && it.incoming }
        if (R.string.contact_unavailable == status) {
          status = 0
        }
      }
      DemoClient.UNSUPPORTED -> status = R.string.contact_unsupported
      DemoClient.UNAVAILABLE -> status = R.string.contact_unavailable
      else                   -> return result.status
    }
    changed()
    return DemoClient.OK
  }
}
