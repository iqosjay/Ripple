package com.roy.android.ripple.modules.notifications

import android.content.Context
import android.os.Parcelable
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import androidx.recyclerview.widget.DefaultItemAnimator
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.common.BaseListAdapter
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView

internal val NoticeTab.title get() = when (this) {
  NoticeTab.ALL      -> R.string.notice_all
  NoticeTab.FRIENDS  -> R.string.notice_friends
  NoticeTab.GROUPS   -> R.string.notice_groups
  NoticeTab.SECURITY -> R.string.notice_security
}

// The host owns a single VirtualActivity stack. Each tab has independent recycler state.
internal sealed class NoticePanel(context: Context, icon: Int, empty: Int) {
  val list = RecyclerListView(context).apply {
    this.emptyState = RecyclerListView.EmptyState(icon, context.getText(empty))
    this.layoutManager = LinearLayoutManager(context)
    this.itemAnimator = DefaultItemAnimator().apply { this.supportsChangeAnimations = false }
    this.setPadding(0, 0, 0, 12.dpi)
    this.clipToPadding = false
  }

  val root = LinearLayout(context).apply {
    this.layoutParams = RecyclerView.LayoutParams(MATCH_PARENT, MATCH_PARENT)
    this.orientation = LinearLayout.VERTICAL
    this.addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
  }

  class All(context: Context) : NoticePanel(context, R.drawable.ic_notice_bell, R.string.notice_none)
  class Friends(context: Context) : NoticePanel(context, R.drawable.ic_contact_new, R.string.contact_requests_empty)
  class Groups(context: Context) : NoticePanel(context, R.drawable.ic_group_people, R.string.notice_no_groups)
  class Security(context: Context, openDevices: () -> Unit) : NoticePanel(context, R.drawable.ic_notice_shield, R.string.notice_no_security) {
    init {
      val button = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
        this.setText(R.string.notice_devices)
        this.setOnClickListener { openDevices() }
      }
      root.addView(button, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.CENTER_HORIZONTAL
        this.bottomMargin = 12.dpi
      })
    }
  }
}

internal class NotificationPagerAdapter(
  select: (Notice, NoticeAction) -> Unit,
  private val openDevices: () -> Unit
) : BaseListAdapter<NoticeTab, NotificationPagerAdapter.Holder>({ it }) {
  class Holder(val panel: NoticePanel) : RecyclerView.ViewHolder(panel.root)

  private val adapters = NoticeTab.entries.associateWith { NotificationAdapter(select) }
  private val positions = mutableMapOf<NoticeTab, Parcelable>()
  private val submitted = mutableMapOf<NoticeTab, List<NoticeRow>>()

  init {
    submitList(NoticeTab.entries)
  }

  override fun getItemViewType(position: Int) = getItem(position).ordinal

  override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
    val context = parent.context
    return Holder(when (NoticeTab.entries[viewType]) {
      NoticeTab.ALL      -> NoticePanel.All(context)
      NoticeTab.FRIENDS  -> NoticePanel.Friends(context)
      NoticeTab.GROUPS   -> NoticePanel.Groups(context)
      NoticeTab.SECURITY -> NoticePanel.Security(context, openDevices)
    })
  }

  override fun onBindViewHolder(holder: Holder, position: Int) {
    val tab = getItem(position)
    holder.panel.list.let { list ->
      list.adapter = adapters.getValue(tab)
      positions.remove(tab)?.let { list.layoutManager?.onRestoreInstanceState(it) }
    }
  }

  override fun onViewRecycled(holder: Holder) {
    val tab = NoticeTab.entries[holder.itemViewType]
    holder.panel.list.let { list ->
      list.layoutManager?.onSaveInstanceState()?.let { positions[tab] = it }
      list.adapter = null
    }
    super.onViewRecycled(holder)
  }

  fun render(rows: List<NoticeRow.Item>, pending: Set<String>) {
    for ((tab, adapter) in adapters) {
      val filtered = rows.filter { NoticeTab.ALL == tab || tab == it.event.tab }
      val (waiting, recent) = filtered.partition { it.key in pending }
      val next = buildList<NoticeRow> {
        if (waiting.isNotEmpty()) {
          add(NoticeRow.Section(R.string.notice_pending))
          addAll(waiting)
        }
        if (recent.isNotEmpty()) {
          add(NoticeRow.Section(R.string.notice_recent))
          addAll(recent)
        }
      }
      if (next != submitted[tab]) {
        submitted[tab] = next
        adapter.submitList(next)
      }
    }
  }
}
