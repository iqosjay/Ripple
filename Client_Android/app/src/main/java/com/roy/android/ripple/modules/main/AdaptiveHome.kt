package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.res.ColorStateList
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.google.android.material.navigationrail.NavigationRailView
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.Actionbar
import lib.roy.android.ktv.base.VirtualActivity
import lib.roy.android.ktv.widget.ActivityLayout

// Both panes belong to the same navigation stack, session, back dispatcher and IME owner.
internal class AdaptiveHome(
  private val context: Context,
  private val stack: ActivityLayout,
  private val detailBar: Actionbar,
  private val header: FrameLayout,
  content: LinearLayout
) {
  private val colors = context.palette()
  private val size = context.resources.configuration.screenWidthDp
  private val listWidth = when {
    1200 <= size -> 412.dpi
    840 <= size  -> 360.dpi
    else         -> 0
  }
  private val listBar = if (0 < listWidth) {
    Actionbar(context).apply {
      this.isVisible = false
      header.addView(this, FrameLayout.LayoutParams(listWidth, 64.dpi, Gravity.START))
    }
  } else {
    null
  }
  val root = LinearLayout(context).apply {
    this.orientation = LinearLayout.HORIZONTAL
    this.clipChildren = false
    this.setBackgroundColor(colors.surface)
    this.addView(content, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
  }

  private var started = false
  var list: DialogListActivity? = null
    private set
  private var room = 0
  private val empty by lazy { emptyPane() }
  private val rail = if (1200 <= size) {
    navigation().also { root.addView(it, 0, LinearLayout.LayoutParams(80.dpi, MATCH_PARENT)) }
  } else {
    null
  }

  private fun navigation(): NavigationRailView {
    val tint = ColorStateList(
      arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
      intArrayOf(colors.onSecondaryContainer, colors.muted)
    )
    return NavigationRailView(context).apply {
      this.isVisible = false
      this.setBackgroundColor(colors.containerLow)
      this.itemIconTintList = tint
      this.itemTextColor = tint
      this.itemActiveIndicatorColor = ColorStateList.valueOf(colors.secondaryContainer)
      this.menu.add(0, R.string.chat_dialogs, 0, R.string.chat_dialogs).setIcon(R.drawable.ic_adaptive_chats)
      this.menu.add(0, R.string.chat_contacts, 1, R.string.chat_contacts).setIcon(R.drawable.ic_contacts)
      this.menu.add(0, R.string.dialogs_archived, 2, R.string.dialogs_archived).setIcon(R.drawable.ic_dialog_archive)
      this.menu.add(0, R.string.settings_title, 3, R.string.settings_title).setIcon(R.drawable.ic_settings)
      this.setOnItemSelectedListener { item ->
        val page = list ?: return@setOnItemSelectedListener false
        when (item.itemId) {
          R.string.chat_dialogs     -> page.returnHome()
          R.string.chat_contacts    -> page.openContacts()
          R.string.dialogs_archived -> page.openArchive()
          R.string.settings_title   -> page.openSettings()
        }
        false
      }
    }
  }

  private fun emptyPane() = LinearLayout(context).apply {
    this.gravity = Gravity.CENTER
    this.orientation = LinearLayout.VERTICAL
    this.setBackgroundColor(colors.containerLow)
    this.addView(ImageView(context).apply {
      this.setImageResource(R.drawable.chat_camp)
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }, 144.dpi, 144.dpi)
    this.addView(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium)
      this.setText(R.string.adaptive_choose_chat)
      this.setTextColor(colors.text)
      this.gravity = Gravity.CENTER
      this.setPadding(24.dpi, 16.dpi, 24.dpi, 16.dpi)
    }, MATCH_PARENT, WRAP_CONTENT)
    this.addView(MaterialButton(context).apply {
      this.setText(R.string.chat_contacts)
      this.setOnClickListener { list?.openContacts() }
    }, WRAP_CONTENT, WRAP_CONTENT)
  }

  fun insets(top: Int) {
    rail?.setPadding(0, top, 0, 0)
  }

  fun show(activity: VirtualActivity): Boolean {
    val bar = listBar ?: return false
    val previous = list
    val owner = when (activity) {
      is DialogListActivity -> activity
      is ChatActivity       -> stack.lastMatching { it is DialogListActivity } as? DialogListActivity
      else                  -> null
    }
    if (owner !== previous) {
      previous?.accompany(0)
      bar.release()
    }
    list = owner
    room = if (null != owner && activity is ChatActivity) {
      RippleRoutes.directId(activity.route) ?: RippleRoutes.groupChatId(activity.route)?.let { -it } ?: 0
    } else {
      0
    }
    stack.arrangePanes(owner, listWidth)
    val split = null != owner
    rail?.isVisible = split
    bar.isVisible = split
    detailBar.isVisible = activity !== owner
    val params = detailBar.layoutParams as FrameLayout.LayoutParams
    params.marginStart = if (split) { listWidth } else { 0 }
    detailBar.layoutParams = params
    if (null == empty.parent) {
      stack.addView(empty, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT).apply { this.marginStart = listWidth })
    }
    empty.isVisible = activity === owner
    if (null != owner) {
      rail?.menu?.findItem(if (RippleRoutes.ARCHIVED == owner.route) { R.string.dialogs_archived } else { R.string.chat_dialogs })?.isChecked = true
      bar.show(owner.actionbar)
      if (started) {
        bar.resumeInput()
        owner.accompany(room)
      }
    }
    return activity === owner
  }

  fun drawerOffset(offset: Float) {
    (if (null == list) { detailBar } else { listBar })?.setDrawerOffset(offset)
  }

  fun start() {
    started = true
    if (null != list) {
      listBar?.resumeInput()
      list?.accompany(room)
    }
  }

  fun stop() {
    started = false
    listBar?.suspendInput()
    list?.accompany(0)
  }

  fun reset() {
    stop()
    listBar?.release()
    list = null
    room = 0
  }
}
