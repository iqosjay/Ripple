package com.roy.android.ripple.modules.main

import android.content.Context
import android.content.DialogInterface
import android.view.Gravity
import android.view.View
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
import androidx.recyclerview.widget.RecyclerView
import com.roy.android.ripple.R
import com.roy.android.ripple.modules.debug.DebugVersion
import com.roy.android.ripple.modules.profile.UserProfile
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.toggleMode
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.ProfileAvatar
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

internal class MainDrawer(
  private val host: AppCompatActivity,
  content: View,
  private val profile: () -> Unit,
  private val settings: () -> Unit,
  private val about: () -> Unit,
  private val licenses: () -> Unit,
  private val logout: () -> Unit,
  private val theme: () -> Unit,
  private val requestDebug: () -> Unit
) {
  private val context = content.context
  private val colors = context.palette()
  private val dialogs = DrawerDialogs(context)
  private var confirmation: Job? = null
  private var account = 0
  private var profileOwner: Int? = null
  private val menu = menuView(context)
  private val version = DebugVersion(context, ::showDebug)
  private val panel = LinearLayout(context).apply {
    this.orientation = LinearLayout.VERTICAL
    this.setBackgroundColor(colors.surface)
    this.addView(menu, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    this.addView(version.label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
      this.gravity = Gravity.END
      this.marginEnd = 24.dpi
    })
  }

  val root: DrawerLayout = DrawerLayout(context).apply {
    this.id = R.id.drawer_root
    this.drawerElevation = 16.dpf
    this.setDrawerTitle(GravityCompat.START, host.getString(R.string.app_name))
    this.addView(content, DrawerLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    this.addView(panel, DrawerLayout.LayoutParams(panelWidth(host.resources.displayMetrics.widthPixels), MATCH_PARENT, Gravity.START))
    this.setDrawerLockMode(DrawerLayout.LOCK_MODE_LOCKED_CLOSED, panel)
    this.addDrawerListener(object : DrawerLayout.SimpleDrawerListener() {
      override fun onDrawerClosed(drawerView: View) = version.reset()
    })
    this.addOnLayoutChangeListener { _, left, _, right, _, _, _, _, _ ->
      val targetWidth = panelWidth(right - left)
      panel.let {
        if (it.layoutParams.width != targetWidth) {
          it.layoutParams = it.layoutParams.apply { this.width = targetWidth }
        }
      }
    }
    ViewCompat.setOnApplyWindowInsetsListener(this) { _, insets ->
      val edges = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      panel.setPadding(edges.left, edges.top, edges.right, edges.bottom)
      insets
    }
  }

  private val transition: DrawerProfileTransition = DrawerProfileTransition(root, panel, menu)

  init {
    // DrawerLayout restores its own locks across recreation. The active activity decides access.
    root.doOnLayout { updateLock() }
    // doOnDetach would run immediately because the new drawer is not attached yet.
    root.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
      override fun onViewAttachedToWindow(v: View) {}

      override fun onViewDetachedFromWindow(v: View) {
        finishTransition()
        dismissDialogs()
      }
    })
  }

  fun finishTransition() {
    transition.finish()
  }

  private fun panelWidth(available: Int) = (available - 64.dpi).coerceIn(1, 320.dpi)

  private fun menuView(context: Context) = RecyclerView(context).apply {
    this.layoutManager = LinearLayoutManager(context)
    this.itemAnimator = null
    this.setPadding(0, 0, 0, 8.dpi)
    this.setBackgroundColor(colors.surface)
  }

  fun updateProfile(profile: UserProfile?) {
    (menu.adapter as? MainDrawerAdapter)?.updateProfile(profile)
  }

  fun bind(userId: Int, profile: UserProfile?, target: ProfileAvatar?): Boolean {
    val active = userId.coerceAtLeast(0)
    if (account == active && profileOwner == target?.id) {
      return false
    }
    finishTransition()
    dismissDialogs()
    val returning = profileOwner == active
    val opening = target?.takeIf { it.id == account && root.isDrawerOpen(panel) }
    profileOwner = target?.id
    account = active
    if (null != opening) {
      transition.start(opening)
    } else if (returning) {
      // Keep the scroll position and let any in-flight drawer close finish uninterrupted.
      updateProfile(profile)
    } else {
      // A restored profile may be the first visible page after recreation.
      val owner = profileOwner ?: active
      menu.adapter = if (0 == owner) { null } else { MainDrawerAdapter(owner, colors, ::showProfile, ::select, profile) }
    }
    updateLock()
    return null != opening
  }

  private fun updateLock() {
    val locked = 0 == account
    root.let {
      if (locked && null == profileOwner) {
        it.closeDrawer(panel, false)
      }
      it.setDrawerLockMode(if (locked) { DrawerLayout.LOCK_MODE_LOCKED_CLOSED } else { DrawerLayout.LOCK_MODE_UNLOCKED }, panel)
    }
  }

  fun open() {
    if (0 != account) {
      root.openDrawer(panel)
    }
  }

  fun isVisible() = root.isDrawerVisible(panel)

  fun openImmediately() {
    if (0 != account) {
      root.openDrawer(panel, false)
    }
  }

  fun closeIfOpen(): Boolean {
    if (0 == account || !root.isDrawerVisible(panel)) {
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
      if (DialogInterface.BUTTON_POSITIVE == button && userId == account && root.isAttachedToWindow && !host.isFinishing && !host.isDestroyed) {
        root.closeDrawer(panel, false)
        logout()
      }
    }
  }

  private fun showProfile(userId: Int) {
    if (userId == account && root.isAttachedToWindow && root.isDrawerOpen(panel)) {
      profile()
    }
  }

  private fun showDebug() {
    if (0 != account && root.isAttachedToWindow && root.isDrawerOpen(panel)) {
      root.closeDrawer(panel, false)
      requestDebug()
    }
  }

  private fun select(item: DrawerEntry, source: View) {
    if (0 == account || !root.isDrawerOpen(panel)) {
      return
    }
    when (item) {
      DrawerEntry.HEADER   -> context.toggleMode(source)
      DrawerEntry.THEME    -> {
        root.closeDrawer(panel, false)
        theme()
      }
      DrawerEntry.SETTINGS -> {
        root.closeDrawer(panel, false)
        settings()
      }
      DrawerEntry.ABOUT    -> {
        root.closeDrawer(panel, false)
        about()
      }
      DrawerEntry.LICENSES -> {
        root.closeDrawer(panel, false)
        licenses()
      }
      DrawerEntry.LOGOUT   -> confirmLogout()
    }
  }
}
