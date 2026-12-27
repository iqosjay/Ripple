package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.DialogInterface
import android.graphics.Outline
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.GravityCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.doOnLayout
import androidx.drawerlayout.widget.DrawerLayout
import androidx.lifecycle.lifecycleScope
import androidx.recyclerview.widget.LinearLayoutManager
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.debug.DebugVersion
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.widgets.ProfileAvatar
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.toggleMode
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.RecyclerListView
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

internal class MainDrawer(
  private val host: AppCompatActivity,
  content: View,
  private val currentList: () -> DialogListActivity?
) {
  var onSlide: ((Float) -> Unit)? = null
  var onRequestDebug: (() -> Unit)? = null
  var onLogout: (() -> Unit)? = null

  private val context = content.context
  private val colors = context.palette()
  private val dialogs = DrawerDialogs(context)
  private var confirmation: Job? = null
  private var account = 0
  private var enabled = false
  private val menu = menuView(context)
  private val version = DebugVersion(context, ::showDebug)
  private val panel = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    val radius = 16.dpf
    this.background = GradientDrawable().apply {
      // A translucent outline keeps DrawerLayout drawing the content behind the two end corners.
      this.setColor(this@MainDrawer.colors.containerLow)
      this.cornerRadii = if (View.LAYOUT_DIRECTION_RTL == context.resources.configuration.layoutDirection) {
        floatArrayOf(radius, radius, 0f, 0f, 0f, 0f, radius, radius)
      } else {
        floatArrayOf(0f, 0f, radius, radius, radius, radius, 0f, 0f)
      }
    }
    this.outlineProvider = object : ViewOutlineProvider() {
      override fun getOutline(view: View, outline: Outline) {
        val rtl = View.LAYOUT_DIRECTION_RTL == view.layoutDirection
        val shift = 16.dpi
        val left = if (rtl) { 0 } else { -shift }
        val right = if (rtl) { view.width + shift } else { view.width }
        outline.setRoundRect(left, 0, right, view.height, radius)
      }
    }
    this.clipToOutline = true
    ViewCompat.setOnApplyWindowInsetsListener(this) { view, insets ->
      val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val start = if (View.LAYOUT_DIRECTION_RTL == view.layoutDirection) { safe.right } else { safe.left }
      view.setPaddingRelative(start, safe.top, 0, safe.bottom)
      insets
    }
    this.addView(menu, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    this.addView(version.label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
      this.gravity = Gravity.START
      this.marginStart = 16.dpi
    })
  }

  val root: DrawerLayout = HomeDrawerLayout(context).apply {
    this.id = R.id.drawer_root
    this.drawerElevation = 1.dpf
    this.setScrimColor(0x52000000)
    this.setDrawerTitle(GravityCompat.START, host.getString(R.string.app_name))
    this.addView(content, DrawerLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    this.addView(panel, DrawerLayout.LayoutParams(panelWidth(host.resources.displayMetrics.widthPixels), MATCH_PARENT, Gravity.START))
    this.setDrawerLockMode(DrawerLayout.LOCK_MODE_LOCKED_CLOSED, panel)
    this.addDrawerListener(object : DrawerLayout.SimpleDrawerListener() {
      override fun onDrawerSlide(drawerView: View, slideOffset: Float) {
        onSlide?.invoke(slideOffset)
      }

      override fun onDrawerOpened(drawerView: View) {
        onSlide?.invoke(1f)
      }

      override fun onDrawerClosed(drawerView: View) {
        onSlide?.invoke(0f)
        version.reset()
      }
    })
    this.addOnLayoutChangeListener { _, left, _, right, _, _, _, _, _ ->
      val targetWidth = panelWidth(right - left)
      panel.let {
        if (it.layoutParams.width != targetWidth) {
          it.layoutParams = it.layoutParams.apply { this.width = targetWidth }
        }
      }
    }
  }

  private val transition = DrawerProfileTransition(root, panel, menu)
  private val normalFocus = root.descendantFocusability
  private val normalAccessibility = root.importantForAccessibility

  init {
    // DrawerLayout restores its own locks across recreation. The active activity decides access.
    root.doOnLayout {
      updateLock()
      // Restoring an open drawer before the first layout skips onDrawerSlide.
      onSlide?.invoke(if (root.isDrawerOpen(panel)) { 1f } else { 0f })
    }
    // doOnDetach would run immediately because the new drawer is not attached yet.
    root.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
      override fun onViewAttachedToWindow(v: View) {}

      override fun onViewDetachedFromWindow(v: View) {
        transition.finish()
        dismissDialogs()
      }
    })
  }

  private fun panelWidth(available: Int) = (available - 64.dpi).coerceIn(1, 360.dpi)

  private fun menuView(context: Context) = RecyclerListView(context).apply {
    this.isEmptyViewEnabled = false
    this.layoutManager = LinearLayoutManager(context)
    this.itemAnimator = null
    this.setPadding(0, 0, 0, 8.dpi)
    this.setBackgroundColor(colors.containerLow)
  }

  fun updateRequests(count: Int) {
    (menu.adapter as? MainDrawerAdapter)?.updateRequests(count)
  }

  // The drawer also owns the shared toolbar and both panes. Keep Tab and TalkBack inside the menu.
  fun coveredByMenu(covered: Boolean) {
    root.run {
      descendantFocusability = if (covered) { ViewGroup.FOCUS_BLOCK_DESCENDANTS } else { normalFocus }
      importantForAccessibility = if (covered) { View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS } else { normalAccessibility }
      if (covered && hasFocus()) {
        clearFocus()
      }
    }
  }

  fun updateProfile(profile: UserProfile?) {
    (menu.adapter as? MainDrawerAdapter)?.updateProfile(profile)
  }

  fun bind(userId: Int, profile: UserProfile?, allowOpen: Boolean, target: ProfileAvatar?): Boolean {
    val owner = userId.coerceAtLeast(0)
    val active = allowOpen && 0 < owner
    if (account == owner && enabled == active) {
      return false
    }
    transition.finish()
    val opening = target?.takeIf { enabled && it.id == account && account == owner && root.isDrawerOpen(panel) }
    dismissDialogs()
    enabled = active
    // Locking the drawer should preserve scroll position within the same account.
    if (owner != account) {
      account = owner
      menu.adapter = if (0 == owner) {
        null
      } else {
        MainDrawerAdapter(owner, colors).apply {
          this.onOpenProfile = ::showProfile
          this.onSelect = ::select
          this.updateProfile(profile)
        }
      }
    } else if (enabled) {
      updateProfile(profile)
    }
    opening?.let(transition::start)
    updateLock(null != opening)
    return null != opening
  }

  private fun updateLock(animateClose: Boolean = false) {
    root.let {
      if (!enabled && !animateClose) {
        it.closeDrawer(panel, false)
      }
      it.setDrawerLockMode(if (enabled) { DrawerLayout.LOCK_MODE_UNLOCKED } else { DrawerLayout.LOCK_MODE_LOCKED_CLOSED }, panel)
    }
  }

  fun toggle() {
    if (enabled && !closeIfOpen()) {
      root.openDrawer(panel)
    }
  }

  fun isVisible() = root.isDrawerVisible(panel)

  fun openImmediately() {
    if (enabled) {
      root.openDrawer(panel, false)
    }
  }

  fun closeIfOpen(): Boolean {
    if (!enabled || !root.isDrawerVisible(panel)) {
      return false
    }
    root.closeDrawer(panel)
    return true
  }

  private fun dismissDialogs() {
    confirmation?.cancel()
    confirmation = null
    dialogs.dismiss()
  }

  private fun confirmLogout() {
    if (null != confirmation || host.isFinishing || host.isDestroyed || !root.isAttachedToWindow) {
      return
    }
    val userId = account
    confirmation = host.lifecycleScope.launch {
      val button = dialogs.confirmLogout()
      confirmation = null
      if (DialogInterface.BUTTON_POSITIVE == button && enabled && userId == account && root.isAttachedToWindow && !host.isFinishing && !host.isDestroyed) {
        root.closeDrawer(panel, false)
        onLogout?.invoke()
      }
    }
  }

  private fun showProfile(userId: Int) {
    if (enabled && userId == account && root.isAttachedToWindow && root.isDrawerOpen(panel)) {
      currentList()?.openProfile()
    }
  }

  private fun showDebug() {
    if (enabled && root.isAttachedToWindow && root.isDrawerOpen(panel)) {
      root.closeDrawer(panel, false)
      onRequestDebug?.invoke()
    }
  }

  private fun select(item: DrawerEntry, source: View) {
    if (!enabled || !root.isDrawerOpen(panel)) {
      return
    }
    // Bind the target bar before updateLock closes the drawer. Its back arrow is already in place.
    when (item) {
      DrawerEntry.HEADER   -> context.toggleMode(source)
      DrawerEntry.THEME    -> currentList()?.openTheme()
      DrawerEntry.CONTACTS -> currentList()?.openContacts(false)
      DrawerEntry.REQUESTS -> currentList()?.openContacts(true)
      DrawerEntry.SETTINGS -> currentList()?.openSettings()
      DrawerEntry.ABOUT    -> currentList()?.openAbout()
      DrawerEntry.LICENSES -> currentList()?.openLicenses()
      DrawerEntry.LOGOUT   -> confirmLogout()
    }
  }
}
