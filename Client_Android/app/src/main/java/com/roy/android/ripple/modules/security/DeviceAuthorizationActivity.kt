package com.roy.android.ripple.modules.security

import android.os.Handler
import android.os.Looper
import android.view.View
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.widgets.RecyclerListView
import java.text.DateFormat
import java.util.Date

internal class DeviceAuthorizationActivity(
  override val presenter: ChatPresenter, private val focus: String
) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.SECURITY + focus
  override val titleRes = if (32 == focus.length) { R.string.sync_history } else { R.string.sync_title }
  private val security = presenter.security
  private val devices = DeviceAdapter(::select)
  private var active = false
  private var online = false
  private var chosen: Transfer? = null
  private var requestedFrom: Int? = null
  private val handler = Handler(Looper.getMainLooper())
  private val checkExpiry = Runnable {
    if (active && security === presenter.security) {
      security.refresh()
    }
  }

  override fun createBody(): View = RecyclerListView(context).apply {
    this.layoutManager = LinearLayoutManager(context)
    this.adapter = devices
  }

  override fun onStart() {
    active = true
    presenter.attach(this)
    security.refresh()
  }

  override fun onStop() {
    active = false
    requestedFrom = null
    handler.removeCallbacks(checkExpiry)
    presenter.detach(this)
  }

  private fun time(ms: Long) = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(ms))

  override fun render(state: ChatState) {
    if (!active || security !== presenter.security) {
      return
    }
    online = state.online
    val snapshot = security.snapshot
    val idle = online && !security.busy
    handler.removeCallbacks(checkExpiry)
    if (idle && !security.failed) {
      snapshot.tickets.filter { it.pending }.minOfOrNull { it.expires }?.let { deadline ->
        handler.postDelayed(checkExpiry, (deadline - System.currentTimeMillis() + 500L).coerceAtLeast(15_000L))
      }
    }
    if (null != requestedFrom && !security.busy) {
      val ticket = snapshot.tickets.firstOrNull { !it.incoming && it.pending && it.source == requestedFrom }
      requestedFrom = null
      if (null != ticket) {
        presenter.securityDetail(ticket.id)?.let(::presentActivity)
        return
      }
    }
    val rows = buildList {
      if (!online || security.failed) {
        add(DeviceRow("retry", context.getString(if (online) { R.string.sync_failed } else { R.string.chat_connecting }),
          primary = if (online) { R.string.sync_retry } else { 0 }, enabled = idle))
      }
      if (snapshot.devices.isEmpty()) {
        return@buildList
      }
      if (32 == focus.length) {
        val t = snapshot.tickets.find { it.id == focus }
        chosen = t
        if (null == t) {
          add(DeviceRow("expired", context.getString(R.string.sync_expired)))
        } else {
          val label = context.platformName(t.other)
          add(DeviceRow("request", label, time(t.created) + "\n" + t.description(context)))
          if (t.pending) {
            val explain = context.getString(if (t.incoming) { R.string.sync_allow_hint } else { R.string.sync_verify })
            val allow = if (t.incoming && !security.canStop(t)) { R.string.sync_approve } else { 0 }
            val stop = if (t.incoming) { R.string.sync_deny } else { R.string.sync_cancel }
            add(DeviceRow(t.id, context.getString(R.string.sync_compare), explain + "\n" +
              context.getString(R.string.sync_deadline, time(t.expires)), t.code, allow, stop, idle || online && security.canStop(t)))
          }
        }
        return@buildList
      }
      val other = snapshot.devices.filter { 1 != it.platform }
      add(DeviceRow("help", context.getString(R.string.sync_history),
        context.getString(if (other.isEmpty()) { R.string.sync_alone } else { R.string.sync_explain })))
      for (t in snapshot.tickets) {
        if (t.pending) {
          add(DeviceRow(t.id, context.platformName(t.other), t.description(context),
            primary = R.string.sync_details, enabled = true))
        }
      }
      for (d in snapshot.devices.sortedByDescending { it.id == focus }) {
        val here = 1 == d.platform
        val canAsk = !here && snapshot.tickets.none { it.pending && !it.incoming && it.source == d.platform }
        val name = context.platformName(d.platform)
        add(DeviceRow(d.id, if (here) { context.getString(R.string.sync_here, name) } else { name },
          context.getString(R.string.sync_since, time(d.time)), primary = if (canAsk) { R.string.sync_request } else { 0 },
          enabled = idle))
      }
    }
    devices.submitList(rows)
  }

  private fun select(id: String, primary: Boolean) {
    if (!active || security !== presenter.security || !presenter.signedIn) {
      return
    }
    when {
      "retry" == id                               -> security.refresh()
      32 == focus.length                          -> chosen?.takeIf { online && it.id == id }?.let { security.review(it, primary) }
      32 == id.length                             -> presenter.securityDetail(id)?.let(::presentActivity)
      online && !security.busy && 64 == id.length -> security.snapshot.devices.find { it.id == id }?.let {
        requestedFrom = it.platform
        security.request(it.platform)
      }
    }
  }
}
