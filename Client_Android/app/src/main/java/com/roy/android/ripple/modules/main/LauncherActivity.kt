package com.roy.android.ripple.modules.main

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.view.ContextThemeWrapper
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.about.AboutActivity
import com.roy.android.ripple.modules.about.LicensesActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatAttachment
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.DialogListActivity
import com.roy.android.ripple.modules.chat.LoginActivity
import com.roy.android.ripple.modules.chat.MediaChoice
import com.roy.android.ripple.modules.chat.SessionVault
import com.roy.android.ripple.modules.connection.ConnectionActivity
import com.roy.android.ripple.modules.connection.ConnectionPresenter
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.settings.HelpActivity
import com.roy.android.ripple.modules.settings.LanguageActivity
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.PaletteHost
import com.roy.android.ripple.modules.theme.ThemeActivity
import com.roy.android.ripple.modules.theme.ThemeEditorActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.widgets.dpi
import lib.roy.android.ktv.widget.ActivityLayout

class LauncherActivity : AppCompatActivity(), PaletteHost {
  private companion object {
    const val ROUTES = "routes"
  }

  private lateinit var stage: FrameLayout
  private lateinit var reveal: ThemeReveal
  private lateinit var pages: ActivityLayout
  private lateinit var bars: ActionbarHost
  private lateinit var drawer: MainDrawer
  private class Presenters(val connection: ConnectionPresenter, val chat: ChatPresenter)

  private lateinit var presenters: Presenters
  private val connection get() = presenters.connection
  private val chat get() = presenters.chat
  private val certificate = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    if (null != uri) {
      connection.importCA(uri)
    }
  }
  private val network = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted) {
      probe()
    } else {
      connection.permissionDenied()
    }
  }
  private val image = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    prepareImage(uri)
  }
  private var recordingPage: ChatActivity? = null
  private val capturePermissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { grants ->
    val page = recordingPage ?: return@registerForActivityResult
    recordingPage = null
    if (page !== pages.current) {
      return@registerForActivityResult
    }
    // The original press ended when Android opened the permission prompt.
    val video = grants.containsKey(Manifest.permission.CAMERA)
    val message = when {
      grants.isEmpty() || grants.values.any { !it } -> if (video) { R.string.video_permission } else { R.string.media_permission }
      video                                         -> R.string.video_hold
      else                                          -> R.string.voice_hold
    }
    Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
  }

  @Suppress("DEPRECATION")
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    enableEdgeToEdge()
    presenters = lastCustomNonConfigurationInstance as? Presenters ?: ServerStore(applicationContext).let {
      Presenters(ConnectionPresenter(it), ChatPresenter(it, SessionVault(applicationContext)))
    }
    bars = ActionbarHost(this)
    stage = FrameLayout(this)
    reveal = ThemeReveal(stage)
    setContentView(stage)
    mount(savedInstanceState?.getStringArrayList(ROUTES).orEmpty(), false)
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        reveal.cancel()
        val state = (pages.current as? BaseActivity<*>)?.actionbar
        if (drawer.closeIfOpen()) {
          return
        }
        val activeChat = pages.current as? ChatActivity
        if (null != activeChat && activeChat.consumeBack()) {
          return
        }
        if (null != state && state.searchOpen) {
          state.handleBack()
        } else if (!pages.onBackPressed()) {
          isEnabled = false
          try {
            onBackPressedDispatcher.onBackPressed()
          } finally {
            isEnabled = true
          }
        }
      }
    })
  }

  private fun mount(routes: List<String>, openDrawer: Boolean) {
    val colors = palette()
    val themed = ContextThemeWrapper(this, R.style.Theme_Ripple).apply {
      this.applyOverrideConfiguration(Configuration().apply {
        this.uiMode = if (colors.dark) { Configuration.UI_MODE_NIGHT_YES } else { Configuration.UI_MODE_NIGHT_NO }
      })
    }
    val darkIcons = MaterialColors.isColorLight(colors.brand)
    WindowCompat.getInsetsController(window, window.decorView).let {
      it.isAppearanceLightStatusBars = darkIcons
      it.isAppearanceLightNavigationBars = darkIcons
    }
    pages = ActivityLayout(themed)
    val content = LinearLayout(themed).apply {
      this.clipChildren = false
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.brand)
      this.addView(bars.bar, MATCH_PARENT, 56.dpi)
      this.addView(pages, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
    pages.setBackgroundColor(colors.background)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val edges = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      view.setPadding(edges.left, edges.top, edges.right, edges.bottom)
      insets
    }
    drawer = MainDrawer(
      this,
      content,
      profile = { (pages.current as? DialogListActivity)?.openProfile() },
      settings = { (pages.current as? DialogListActivity)?.openSettings() },
      about = { (pages.current as? DialogListActivity)?.openAbout() },
      licenses = { (pages.current as? DialogListActivity)?.openLicenses() },
      logout = chat::logout,
      theme = { (pages.current as? DialogListActivity)?.openTheme() }
    )
    pages.onPageChanged = { page, forward ->
      val state = (page as BaseActivity<*>).actionbar
      state.onSearchMode = {
        if (page === pages.current) {
          updateDrawer()
        }
      }
      bars.show(state, forward)
      updateDrawer()
    }
    stage.addView(drawer.root, MATCH_PARENT, MATCH_PARENT)
    bindPages(routes)
    if (openDrawer) {
      drawer.openImmediately()
    }
    ViewCompat.requestApplyInsets(stage)
  }

  override fun changePalette(source: View, save: () -> Unit) {
    if (!source.isAttachedToWindow || isFinishing || isDestroyed) {
      return
    }
    reveal.start(source) {
      val open = drawer.isVisible()
      val scroll = pages.findViewById<RecyclerView>(R.id.theme_palette)?.layoutManager?.onSaveInstanceState()
      save()
      val routes = pages.routes
      // Preserve the chat connection and the single window bar across resource changes.
      bars.reset()
      pages.let {
        it.onPageChanged = null
        it.close()
      }
      (bars.bar.parent as? ViewGroup)?.removeView(bars.bar)
      stage.removeView(drawer.root)
      mount(routes, open)
      if (null != scroll) {
        pages.findViewById<RecyclerView>(R.id.theme_palette)?.layoutManager?.onRestoreInstanceState(scroll)
      }
      pages.start()
      bars.start()
    }
  }

  private fun updateDrawer() {
    val dialogs = pages.current as? DialogListActivity
    drawer.bind(if (null != dialogs && !dialogs.actionbar.searchOpen) { chat.userId } else { 0 })
  }

  private fun serverPage() = ConnectionActivity(connection, ::selectCA, ::probe)

  private fun bindPages(routes: List<String>) {
    val root = if (chat.signedIn) {
      DialogListActivity(chat, drawer::open, ::chooseMedia)
    } else {
      LoginActivity(chat, ::serverPage)
    }
    val restored = if (root.route != routes.firstOrNull()) {
      emptyList()
    } else {
      routes.drop(1).mapNotNull {
        when (it) {
          ChatActivity.ROUTE        -> if (chat.signedIn) { ChatActivity(chat, ::chooseMedia) } else { null }
          ConnectionActivity.ROUTE  -> if (chat.signedIn) { null } else { serverPage() }
          SettingsActivity.ROUTE    -> SettingsActivity()
          LanguageActivity.ROUTE    -> LanguageActivity()
          HelpActivity.ROUTE        -> HelpActivity()
          AboutActivity.ROUTE       -> if (chat.signedIn) { AboutActivity() } else { null }
          LicensesActivity.ROUTE    -> if (chat.signedIn) { LicensesActivity() } else { null }
          ThemeActivity.ROUTE       -> ThemeActivity()
          ThemeEditorActivity.ROUTE -> ThemeEditorActivity()
          else                      -> if (chat.signedIn) { ProfileActivity.restore(it) } else { null }
        }
      }
    }
    pages.bind(root, restored)
  }

  private fun showRoot() {
    reveal.cancel()
    WindowCompat.getInsetsController(window, pages).hide(WindowInsetsCompat.Type.ime())
    bars.reset()
    pages.close()
    bindPages(emptyList())
    pages.start()
    bars.start()
  }

  private fun chooseMedia(choice: MediaChoice) {
    if (pages.current !is ChatActivity || !chat.signedIn) {
      return
    }
    try {
      when (choice) {
        MediaChoice.IMAGE                    -> image.launch(arrayOf("image/*"))
        MediaChoice.VOICE, MediaChoice.VIDEO -> {
          recordingPage = pages.current as? ChatActivity
          val permissions = if (MediaChoice.VIDEO == choice) {
            arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA)
          } else {
            arrayOf(Manifest.permission.RECORD_AUDIO)
          }
          capturePermissions.launch(permissions)
        }
      }
    } catch (x: Throwable) {
      if (x !is ActivityNotFoundException && x !is SecurityException) {
        throw x
      }
      Toast.makeText(this, R.string.media_invalid, Toast.LENGTH_SHORT).show()
    }
  }

  private fun prepareImage(uri: Uri?) {
    if (null != uri && pages.current is ChatActivity && chat.signedIn) {
      val resolver = applicationContext.contentResolver
      chat.prepareAttachment { ChatAttachment.readImage(resolver, uri) }
    }
  }

  private fun selectCA() {
    try {
      // Document providers often report PEM files as text or generic binary data.
      certificate.launch(arrayOf("*/*"))
    } catch (x: Throwable) {
      if (x !is ActivityNotFoundException) {
        throw x
      }
      Toast.makeText(this, R.string.server_ca_invalid, Toast.LENGTH_LONG).show()
    }
  }

  private fun probe() {
    val granted = 37 > Build.VERSION.SDK_INT ||
      PackageManager.PERMISSION_GRANTED == checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK)
    connection.test({ network.launch(Manifest.permission.ACCESS_LOCAL_NETWORK) }, granted)
  }

  override fun onStart() {
    super.onStart()
    chat.start(::showRoot)
    if (chat.signedIn != (DialogListActivity.ROUTE == pages.routes.firstOrNull())) {
      showRoot()
    } else {
      pages.start()
      bars.start()
    }
  }

  override fun onStop() {
    recordingPage = null
    reveal.cancel()
    bars.stop()
    chat.stop()
    pages.stop()
    super.onStop()
  }

  override fun onSaveInstanceState(outState: Bundle) {
    outState.putStringArrayList(ROUTES, ArrayList(pages.routes))
    super.onSaveInstanceState(outState)
  }

  // Retain the in-flight request, never views or the previous Activity context.
  @Suppress("OVERRIDE_DEPRECATION")
  override fun onRetainCustomNonConfigurationInstance(): Any = presenters

  override fun onDestroy() {
    bars.reset()
    pages.let {
      it.onPageChanged = null
      it.close()
    }
    if (!isChangingConfigurations) {
      connection.close()
      chat.close()
    }
    super.onDestroy()
  }
}
