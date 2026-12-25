package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.DemoClient
import com.roy.android.ripple.modules.profile.UserProfile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal class ContactSync(
  private val wake: () -> Unit,
  private val seen: () -> Set<Long>,
  private val save: (Set<Long>) -> Unit,
  private val changed: () -> Unit
) {
  private class Command(val method: Int, val id: Long, val accept: Boolean = false, val key: ByteArray = newOperationId())

  private class Lookup(val id: Int)

  private var command: Command? = null
  private var lookup: Lookup? = null
  private var refreshing = false
  private var listUnavailable = false
  var found: UserProfile? = null
    private set
  private var visible = false
  private var refreshAt = 0L
  var contacts: List<ContactReply.Contact> = emptyList()
    private set
  private var status = 0

  private var reviewing = false
  var unseen = 0
    private set

  fun friend(id: Int) = contacts.firstOrNull { it.id == id && !it.pending }

  fun review(active: Boolean) {
    reviewing = active
    if (active) {
      updateUnseen()
    }
  }

  private fun updateUnseen() {
    val incoming = contacts.filter { it.pending && it.incoming }.map { it.applicationId }.toSet()
    val previous = seen()
    val viewed = if (reviewing) { incoming } else { previous.intersect(incoming) }
    unseen = incoming.size - viewed.size
    if (viewed != previous) {
      save(viewed)
    }
  }

  val searching get() = null != lookup
  val hasWork get() = null != command || (visible && searching)
  val busy get() = null != command || refreshing || searching
  val message get() = if (listUnavailable && 0 == status) { R.string.contact_unavailable } else { status }

  fun search(id: Int) {
    lookup = if (0 < id) { Lookup(id) } else { null }
    found = null
    status = 0
    if (searching) {
      wake()
    }
  }

  fun show(active: Boolean) {
    visible = active
    if (active) {
      refreshAt = 0
      wake()
    }
  }

  fun request(id: Int) {
    if (!busy && id == found?.data?.id && contacts.none { it.id == id }) {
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

  suspend fun synchronize(link: DemoClient, force: Boolean): Int {
    val action = command
    if (null != action) {
      val result = withContext(Dispatchers.IO) { link.contacts(action.method, action.id, action.key, action.accept) }
      when (result.status) {
        DemoClient.IO_ERROR, DemoClient.TIMEOUT, DemoClient.TLS_ERROR,
        DemoClient.PROTOCOL_ERROR, DemoClient.REJECTED -> return result.status
      }
      command = null
      refreshing = true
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
    val query = lookup
    if (visible && null != query) {
      val (code, profile) = withContext(Dispatchers.IO) {
        val result = link.findUser(query.id)
        result to if (DemoClient.OK == result) { link.profile } else { null }
      }
      when (code) {
        DemoClient.IO_ERROR, DemoClient.TIMEOUT, DemoClient.TLS_ERROR,
        DemoClient.PROTOCOL_ERROR, DemoClient.REJECTED -> return code
      }
      // A new query, clearing the field or leaving search invalidates the old reply.
      if (query === lookup) {
        lookup = null
        found = profile?.let { UserProfile(it, null) }
        status = when (code) {
          DemoClient.OK           -> 0
          DemoClient.NOT_FOUND    -> R.string.contact_not_found
          DemoClient.RATE_LIMITED -> R.string.login_throttled
          DemoClient.UNSUPPORTED  -> R.string.contact_unsupported
          else                    -> R.string.contact_unavailable
        }
        refreshAt = 0
        refreshing = true
        changed()
      }
    }
    if (!force && SystemClock.elapsedRealtime() < refreshAt) {
      return DemoClient.OK
    }
    val result = withContext(Dispatchers.IO) { link.contacts(ContactReply.LIST, 0, byteArrayOf(), false) }
    refreshAt = SystemClock.elapsedRealtime() + 15_000
    listUnavailable = DemoClient.UNAVAILABLE == result.status
    when (result.status) {
      DemoClient.OK          -> {
        refreshing = false
        contacts = result.entries.sortedByDescending { it.pending && it.incoming }
        updateUnseen()
      }
      DemoClient.UNSUPPORTED -> status = R.string.contact_unsupported
      DemoClient.UNAVAILABLE -> Unit
      else                   -> return result.status
    }
    changed()
    return DemoClient.OK
  }
}
