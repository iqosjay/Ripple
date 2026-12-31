package com.roy.android.ripple.modules.contacts

import android.os.SystemClock
import com.roy.android.ripple.R
import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.connection.newOperationId
import com.roy.android.ripple.modules.notifications.NoticeStatus
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.storage.HomeSnapshot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal class ContactSync(
  private val wake: () -> Unit,
  private val decision: (ContactReply.Contact, NoticeStatus) -> Unit,
  private val changed: () -> Unit
) {
  private class Command(val method: Int, val id: Long, val accept: Boolean = false, val key: ByteArray = newOperationId())

  private class Lookup(val value: String)
  private class Remark(val id: Int, val text: String)

  private var remark: Remark? = null
  private var remarkOwner = 0
  private var remarkError = 0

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

  var loaded = false
    private set

  fun restore(snapshot: HomeSnapshot) {
    if (!loaded) {
      contacts = snapshot.contacts
    }
  }

  fun friend(id: Int) = contacts.firstOrNull { it.id == id && !it.pending }

  fun revalidateSearch() {
    val result = found ?: return
    search(result.data.id.toString())
  }

  fun outdated(revisions: Map<Int, Long>): Boolean {
    val profile = found?.data
    if (null != profile && (revisions[profile.id] ?: 0L) > profile.revision) {
      revalidateSearch()
      return true
    }
    return contacts.any { (revisions[it.id] ?: 0L) > it.profile.revision }
  }

  fun invalidateProfiles(id: Int?) {
    if (null == id) {
      revalidateSearch()
    } else if (found?.data?.id == id) {
      found = null
    }
    if (null == id || contacts.any { it.id == id }) {
      contacts = if (null == id) { emptyList() } else { contacts.filterNot { it.id == id } }
      // A temporarily empty list must not evict message history while permissions are being checked.
      loaded = false
      refreshAt = 0L
    }
  }

  val searching get() = null != lookup
  val hasWork get() = null != command || null != remark || (visible && searching)
  val busy get() = null != command || null != remark || refreshing || searching
  val message get() = if (listUnavailable && 0 == status) { R.string.contact_unavailable } else { status }

  fun search(value: String? = null) {
    lookup = value?.let(::Lookup)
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

  fun setRemark(id: Int, value: String): Boolean {
    val contact = friend(id) ?: return false
    val text = normalizeRemark(value) ?: return false
    if (busy || !contact.canSetRemark()) {
      return false
    }
    if (text != contact.remark) {
      remark = Remark(id, text)
      remarkOwner = id
      remarkError = 0
      changed()
      wake()
    }
    return true
  }

  fun remarkStatus(id: Int): Int = when (id) {
    remark?.id  -> R.string.profile_saving
    remarkOwner -> remarkError
    else        -> 0
  }

  suspend fun synchronize(link: RippleClient, force: Boolean, accessChanged: () -> Boolean): Int {
    val edit = remark
    if (null != edit) {
      val code = withContext(Dispatchers.IO) { link.setContactRemark(edit.id, edit.text) }
      when (code) {
        RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR,
        RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> return code
      }
      remark = null
      if (RippleClient.OK == code) {
        contacts = contacts.map {
          if (edit.id == it.id && it.canSetRemark()) {
            ContactReply.Contact(it.applicationId, it.profile, it.incoming, it.pending, edit.text)
          } else {
            it
          }
        }
      } else {
        remarkError = if (RippleClient.RATE_LIMITED == code) { R.string.login_throttled } else { R.string.contact_remark_failed }
      }
      refreshAt = 0L
      changed()
    }
    val action = command
    if (null != action) {
      val result = withContext(Dispatchers.IO) { link.contacts(action.method, action.id, action.key, action.accept) }
      when (result.status) {
        RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR,
        RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> return result.status
      }
      command = null
      if (ContactReply.DECIDE == action.method && RippleClient.OK == result.status) {
        contacts.firstOrNull { it.pending && it.incoming && action.id == it.applicationId }?.let { record ->
          decision(record, if (action.accept) { NoticeStatus.ACCEPTED } else { NoticeStatus.DECLINED })
          contacts = contacts - record
        }
      }
      refreshing = true
      refreshAt = 0
      status = when (result.status) {
        RippleClient.OK           -> if (ContactReply.REQUEST == action.method) { R.string.contact_sent } else { 0 }
        RippleClient.NOT_FOUND    -> R.string.contact_not_found
        RippleClient.UNSUPPORTED  -> R.string.contact_unsupported
        RippleClient.RATE_LIMITED -> R.string.login_throttled
        else                    -> R.string.contact_failed
      }
      changed()
    }
    val query = lookup
    if (visible && null != query) {
      val (code, profile) = withContext(Dispatchers.IO) {
        val result = link.findUser(query.value)
        result to if (RippleClient.OK == result) { link.profile } else { null }
      }
      when (code) {
        RippleClient.IO_ERROR, RippleClient.TIMEOUT, RippleClient.TLS_ERROR,
        RippleClient.PROTOCOL_ERROR, RippleClient.REJECTED -> return code
      }
      if (accessChanged()) {
        return RippleClient.OK
      }
      // A new query, clearing the field or leaving search invalidates the old reply.
      if (query === lookup) {
        lookup = null
        found = profile?.let { UserProfile(it, null) }
        status = when (code) {
          RippleClient.OK           -> 0
          RippleClient.NOT_FOUND    -> R.string.contact_not_found
          RippleClient.RATE_LIMITED -> R.string.login_throttled
          RippleClient.UNSUPPORTED  -> R.string.contact_unsupported
          else                    -> R.string.contact_unavailable
        }
        refreshAt = 0
        refreshing = true
        changed()
      }
    }
    if (!force && SystemClock.elapsedRealtime() < refreshAt) {
      return RippleClient.OK
    }
    return watch(link, accessChanged)
  }

  suspend fun watch(link: RippleClient, accessChanged: () -> Boolean): Int {
    val result = withContext(Dispatchers.IO) { link.contacts(ContactReply.LIST, 0, byteArrayOf(), false) }
    if (RippleClient.OK == result.status && accessChanged()) {
      return RippleClient.OK
    }
    refreshAt = SystemClock.elapsedRealtime() + 15_000
    listUnavailable = RippleClient.UNAVAILABLE == result.status
    when (result.status) {
      RippleClient.OK          -> {
        refreshing = false
        loaded = true
        val friends = result.entries.filterNot { it.pending }.mapTo(hashSetOf()) { it.id }
        contacts.filter { it.pending && !it.incoming && it.id in friends }.forEach { decision(it, NoticeStatus.CONNECTED) }
        contacts = result.entries.sortedByDescending { it.pending && it.incoming }
      }
      RippleClient.UNSUPPORTED -> status = R.string.contact_unsupported
      RippleClient.UNAVAILABLE -> Unit
      else                   -> return result.status
    }
    changed()
    return RippleClient.OK
  }
}
