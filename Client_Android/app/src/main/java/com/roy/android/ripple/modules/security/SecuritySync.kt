package com.roy.android.ripple.modules.security

import android.content.Context
import com.roy.android.ripple.R
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.modules.notifications.SecurityNotice
import com.roy.android.ripple.modules.session.SessionVault
import java.io.DataInputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class LoginDevice(val platform: Int, val time: Long, val id: String)
internal data class Transfer(
  val id: String, val source: Int, val target: Int, val state: Int,
  val created: Long, val expires: Long, val count: Long, val code: String
) {
  val incoming get() = 1 == source
  val pending get() = state in 1..2
  val hasReceivedHistory get() = !incoming && !pending && 0L < count
  val other get() = if (incoming) { target } else { source }

  fun description(context: Context): String = when (state) {
    1    -> context.getString(if (incoming) { R.string.sync_requested } else { R.string.sync_waiting })
    2    -> context.getString(R.string.sync_progress, count)
    3    -> context.getString(R.string.sync_finished, count)
    4    -> context.getString(R.string.sync_declined)
    else -> context.getString(R.string.sync_expired)
  }
}

internal data class SecuritySnapshot(val devices: List<LoginDevice> = emptyList(), val tickets: List<Transfer> = emptyList()) {
  companion object {
    fun decode(data: ByteArray): SecuritySnapshot = DataInputStream(data.inputStream()).use { input ->
      fun ascii(size: Int) = ByteArray(size).also(input::readFully).toString(Charsets.US_ASCII)
      check(1 == input.readUnsignedByte())
      val devices = List(input.readUnsignedByte().also { check(it in 1..6) }) {
        LoginDevice(input.readUnsignedByte(), input.readLong(), ascii(64))
      }
      val tickets = List(input.readUnsignedByte().also { check(it <= 48) }) {
        Transfer(ascii(32), input.readUnsignedByte(), input.readUnsignedByte(), input.readUnsignedByte(),
          input.readLong(), input.readLong(), input.readLong(), ascii(14))
      }
      check(0 == input.available() && 1 == devices.count { 1 == it.platform })
      SecuritySnapshot(devices, tickets)
    }
  }
}

internal class SecuritySync(private val vault: SessionVault, private val wake: () -> Unit, private val changed: () -> Unit) {
  private data class Work(val method: Int, val platform: Int = 0, val ticket: Transfer? = null)
  private var work: Work? = null
  private var running: Work? = null
  var snapshot = SecuritySnapshot()
    private set
  var failed = false
    private set
  val busy get() = 0 != (running?.method ?: 0) || null != work
  fun canStop(ticket: Transfer) = (work ?: running)?.let { 4 == it.method && it.ticket?.id == ticket.id } == true
  val hasWork get() = null != work
  val offer get(): Boolean {
    val local = snapshot.devices.firstOrNull { 1 == it.platform } ?: return false
    return !vault.syncDismissed && snapshot.devices.any { it.time < local.time } && snapshot.tickets.none { !it.incoming && it.state in 1..3 }
  }

  fun notices(): List<SecurityNotice> = buildList {
    val context = vault.application
    val current = snapshot.devices.firstOrNull { 1 == it.platform } ?: return@buildList
    for (d in snapshot.devices) {
      if (d.platform != current.platform && d.time >= current.time) {
        add(SecurityNotice(d.id, context.getString(R.string.sync_login), context.platformName(d.platform), false, R.drawable.ic_notice_shield, d.time))
      }
    }
    for (t in snapshot.tickets) {
      add(SecurityNotice(t.id, context.platformName(t.other), t.description(context), t.pending,
        R.drawable.ic_notice_shield, t.created, t.incoming && t.pending))
    }
  }

  fun refresh() = queue(Work(0))
  fun request(platform: Int) = queue(Work(1, platform))
  fun review(ticket: Transfer, allow: Boolean) {
    if (snapshot.tickets.contains(ticket) && ticket.pending && (!allow || ticket.incoming)) {
      if (!allow && canStop(ticket)) {
        work = Work(3, ticket = ticket)
        changed()
        wake()
      } else {
        queue(Work(if (allow) { 2 } else { 3 }, ticket = ticket))
      }
    }
  }

  private fun queue(item: Work) {
    if (!busy) {
      work = item
      failed = false
      changed()
      wake()
    }
  }

  // Run at most one page per connection loop so calls and new messages stay interactive.
  suspend fun exchange(link: RippleClient, refresh: Boolean): Boolean {
    val requested = null != work
    val item = work ?: if (refresh) { Work(0) } else { return false }
    work = null
    running = item
    val data = try {
      withContext(Dispatchers.IO) {
        link.security(item.method, item.platform, item.ticket?.id.orEmpty(), item.ticket?.code.orEmpty())?.let(SecuritySnapshot::decode)
      }
    } finally {
      running = null
    }
    if (null == data) {
      failed = true
      if (0 != item.method && null == work) {
        work = Work(0)
      }
      changed()
      return false
    }
    val previous = snapshot
    snapshot = data
    val wasFailed = failed
    failed = false
    if (null == work && (2 == item.method || 4 == item.method)) {
      val active = data.tickets.firstOrNull { it.id == item.ticket?.id && it.code == item.ticket?.code && 2 == it.state }
      if (null != active) {
        work = Work(4, ticket = active)
      }
    }
    if (data != previous || requested || wasFailed) {
      changed()
    }
    val known = vault.restoredHistory
    return received().any { it !in known }
  }

  // Cancellation or expiry does not revoke grants already submitted by the other device.
  private fun received() = snapshot.tickets.filter { it.hasReceivedHistory }.mapTo(mutableSetOf()) { it.id }

  // Persist this only after invalidating the SQLite versions, even across process death.
  fun markRestored() {
    vault.restoredHistory = received()
  }
}

internal fun Context.platformName(platform: Int) = resources.getStringArray(R.array.sync_platforms).getOrNull(platform - 1).orEmpty()
