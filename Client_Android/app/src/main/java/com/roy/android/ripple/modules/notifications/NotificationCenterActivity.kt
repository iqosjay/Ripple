package com.roy.android.ripple.modules.notifications

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.core.view.isVisible
import androidx.viewpager2.widget.ViewPager2
import com.google.android.material.tabs.TabLayout
import com.google.android.material.tabs.TabLayoutMediator
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.ChatState
import com.roy.android.ripple.modules.chat.friendChat
import com.roy.android.ripple.modules.group.GroupAction
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import java.util.UUID
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

internal class NotificationCenterActivity(override val presenter: ChatPresenter) : BaseActivity<ChatPresenter>(), ChatPresenter.View {
  override val route = RippleRoutes.NOTIFICATIONS
  override val titleRes = R.string.notice_title
  private val scope = MainScope()
  private val notifications = presenter.notifications
  private val adapter = NotificationPagerAdapter(::select) { openSecurity("") }
  private lateinit var pager: ViewPager2
  private lateinit var mediator: TabLayoutMediator
  private lateinit var status: TextView
  private var active = false
  private var online = false
  private var entries = emptyList<Notice>()
  private var pendingGroup: String? = null
  private var latest: ChatState? = null

  // A decision changes the actions in place. Regroup only on a subsequent visit.
  private val pending = linkedSetOf<String>()

  private val selection = object : ViewPager2.OnPageChangeCallback() {
    override fun onPageSelected(position: Int) {
      notifications.selectedTab = NoticeTab.entries[position]
      markViewed()
    }
  }

  override fun createBody(): View {
    val colors = context.palette()
    val tabs = TabLayout(context).apply {
      this.tabMode = TabLayout.MODE_AUTO
      this.setBackgroundColor(colors.surface)
      this.setTabTextColors(colors.muted, colors.primary)
      this.setSelectedTabIndicatorColor(colors.primary)
    }
    pager = ViewPager2(context).apply {
      this.adapter = this@NotificationCenterActivity.adapter
      this.setCurrentItem(notifications.selectedTab.ordinal, false)
      this.registerOnPageChangeCallback(selection)
    }
    mediator = TabLayoutMediator(tabs, pager) { tab, position ->
      tab.setText(NoticeTab.entries[position].title)
    }.apply { this.attach() }
    status = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setPadding(16.dpi, 8.dpi, 16.dpi, 8.dpi)
      this.isVisible = false
    }
    return LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(tabs, MATCH_PARENT, WRAP_CONTENT)
      this.addView(status, MATCH_PARENT, WRAP_CONTENT)
      this.addView(pager, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
  }

  override fun onStart() {
    active = true
    presenter.selectRoom(0)
    presenter.contacts.search()
    presenter.contacts.show(true)
    presenter.attach(this)
  }

  override fun onStop() {
    active = false
    presenter.contacts.show(false)
    presenter.detach(this)
    latest = null
  }

  override fun onDestroy() {
    scope.cancel()
    mediator.detach()
    pager.unregisterOnPageChangeCallback(selection)
    pager.adapter = null
  }

  fun markViewed() {
    if (active && presenter.resumed && notifications === presenter.notifications) {
      notifications.viewed(entries, notifications.selectedTab)
    }
  }

  override fun render(state: ChatState) {
    if (!active || notifications !== presenter.notifications) {
      return
    }
    latest = state
    online = state.online
    val contacts = presenter.contacts
    val message = if (online) { contacts.message } else { R.string.chat_connecting }
    status.let {
      it.isVisible = 0 != message
      if (0 != message) {
        val colors = context.palette()
        it.setTextColor(if (online) { colors.error } else { colors.muted })
        it.setText(message)
      }
    }
    entries = notifications.entries(presenter)
    pending.retainAll(entries.mapTo(hashSetOf()) { it.key })
    entries.filter { it.pending }.forEach { pending.add(it.key) }
    val positions = pending.withIndex().associate { it.value to it.index }
    val rows = entries.sortedWith(compareBy<Notice> { positions[it.key] ?: Int.MAX_VALUE }.thenByDescending { it.timeMs }).map { event ->
      val enabled = online && if (NoticeTab.GROUPS == event.tab) { null == pendingGroup } else { !contacts.busy }
      val messageAllowed = NoticeTab.FRIENDS == event.tab &&
        (NoticeStatus.ACCEPTED == event.status || NoticeStatus.CONNECTED == event.status) && null != contacts.friend(event.subject)
      NoticeRow.Item(event, enabled, messageAllowed, state.profiles.entries[event.subject]?.photo)
    }
    adapter.render(rows, pending)
    markViewed()
  }

  private fun openSecurity(id: String) {
    if (active && notifications === presenter.notifications) {
      presenter.securityDetail(id)?.let(::presentActivity)
    }
  }

  private fun select(event: Notice, action: NoticeAction) {
    if (!active || notifications !== presenter.notifications || !presenter.signedIn ||
        entries.none { it.key == event.key && it.status == event.status }) {
      return
    }
    when (action) {
      NoticeAction.DETAILS -> event.security?.let { openSecurity(it.id) }
      NoticeAction.MESSAGE -> presenter.friendChat(event.subject)?.let { presentActivity(ChatActivity(presenter, it)) }
      else                 -> {
        if (!online || NoticeStatus.INCOMING != event.status) {
          return
        }
        val accept = NoticeAction.ACCEPT == action
        if (NoticeTab.FRIENDS == event.tab) {
          presenter.contacts.let { contacts ->
            val person = contacts.contacts.firstOrNull { it.id == event.subject && it.applicationId == event.application } ?: return
            contacts.decide(person, accept)
          }
        } else if (NoticeTab.GROUPS == event.tab && null == pendingGroup) {
          reviewGroup(event, accept)
        }
      }
    }
  }

  private fun reviewGroup(event: Notice, accept: Boolean) {
    val groups = presenter.groups
    val details = groups.threads[event.group]?.details(presenter.userId) ?: return
    if (event.subject != details.request(event.application)?.userId) {
      return
    }
    pendingGroup = event.key
    latest?.let(::render)
    scope.launch {
      try {
        groups.execute(event.group, GroupAction.DecideJoin(event.application, accept), UUID.randomUUID())
      } catch (x: Throwable) {
        currentCoroutineContext().ensureActive()
        if (active && groups === presenter.groups) {
          Toast.makeText(context, R.string.group_action_failed, Toast.LENGTH_SHORT).show()
        }
      } finally {
        pendingGroup = null
        latest?.let(::render)
      }
    }
  }
}
