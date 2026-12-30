package com.roy.android.ripple.modules.main

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.LocaleList
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.activity.BackEventCompat
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.color.MaterialColors
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.base.EventCenter
import com.roy.android.ripple.modules.about.AboutActivity
import com.roy.android.ripple.modules.about.LicenseDetailActivity
import com.roy.android.ripple.modules.about.LicenseNotice
import com.roy.android.ripple.modules.about.LicensesActivity
import com.roy.android.ripple.modules.auth.LoginActivity
import com.roy.android.ripple.modules.auth.LoginDraft
import com.roy.android.ripple.modules.auth.PasswordSetupActivity
import com.roy.android.ripple.modules.auth.RegisterActivity
import com.roy.android.ripple.modules.auth.ResetPasswordActivity
import com.roy.android.ripple.modules.chat.ChatActivity
import com.roy.android.ripple.modules.chat.ChatPresenter
import com.roy.android.ripple.modules.chat.composer.MediaChoice
import com.roy.android.ripple.modules.chat.composer.MediaPicker
import com.roy.android.ripple.modules.chat.friendChat
import com.roy.android.ripple.modules.connection.ServerStore
import com.roy.android.ripple.modules.contacts.ContactsActivity
import com.roy.android.ripple.modules.notifications.NotificationCenterActivity
import com.roy.android.ripple.modules.notifications.SecurityBanner
import com.roy.android.ripple.modules.debug.DebugAccess
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.debug.DebugPresenter
import com.roy.android.ripple.modules.group.GroupCreateActivity
import com.roy.android.ripple.modules.group.GroupDetailActivity
import com.roy.android.ripple.modules.media.ChatAttachment
import com.roy.android.ripple.modules.media.ChatMediaHost
import com.roy.android.ripple.modules.media.MediaPreviewWindow
import com.roy.android.ripple.modules.profile.AvatarCropActivity
import com.roy.android.ripple.modules.profile.AvatarCropPresenter
import com.roy.android.ripple.modules.profile.ProfileActivity
import com.roy.android.ripple.modules.profile.ProfileOrigin
import com.roy.android.ripple.modules.profile.ProfilePicker
import com.roy.android.ripple.modules.scan.QRCodeActivity
import com.roy.android.ripple.modules.scan.QRPermission
import com.roy.android.ripple.modules.scan.ScanActivity
import com.roy.android.ripple.modules.scan.ScanPermission
import com.roy.android.ripple.App
import com.roy.android.ripple.modules.settings.HelpActivity
import com.roy.android.ripple.modules.settings.LanguageActivity
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.chat.ChatTarget
import com.roy.android.ripple.modules.theme.PaletteHost
import com.roy.android.ripple.modules.theme.RippleTheme
import com.roy.android.ripple.modules.theme.ThemeActivity
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import java.io.File
import lib.roy.android.ktv.base.VirtualActivity
import lib.roy.android.ktv.widget.ActivityLayout

class LauncherActivity : AppCompatActivity(), PaletteHost, ProfilePicker, MediaPicker, ChatMediaHost, ScanPermission, QRPermission {
  private companion object {
    const val DEBUG_PROMPT_SOURCE = "debug_prompt_source"
  }

  private var mountedLocales = LocaleList.getEmptyLocaleList()
  private var mountedScreenLayout = Configuration.SCREENLAYOUT_SIZE_UNDEFINED
  private var mountedPreference = ""
  private var configurationPending = false
  private val configurationRefresh = Runnable { refreshConfiguration() }
  private lateinit var stage: FrameLayout
  private lateinit var mediaWindow: MediaPreviewWindow
  private lateinit var reveal: ThemeReveal
  private lateinit var activityLayout: ActivityLayout
  private lateinit var bars: ActionbarHost
  private lateinit var drawer: MainDrawer
  private lateinit var adaptive: AdaptiveHome
  private fun currentList() = adaptive.list ?: activityLayout.currentActivity as? DialogListActivity
  private class Presenters(val servers: ServerStore, val chat: ChatPresenter) {
    var debug: DebugPresenter? = null
    var draft: LoginDraft? = null
    var crop: AvatarCropPresenter? = null
    var avatarSession: Any? = null

    fun clearCrop() {
      crop?.close()
      crop = null
    }

    fun clearDebug() {
      debug?.close()
      debug = null
    }
  }

  private lateinit var presenters: Presenters
  private val chat get() = presenters.chat
  private val certificate = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    if (null != uri && activityLayout.currentActivity is DebugActivity && !chat.signedIn) {
      presenters.debug?.importCA(uri)
    }
  }
  private val network = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (activityLayout.currentActivity !is DebugActivity) {
      return@registerForActivityResult
    }
    if (granted) {
      probe()
    } else {
      presenters.debug?.permissionDenied()
    }
  }
  // The document picker can stop this host before it delivers the result to the original chat.
  private var imageActivity: ChatActivity? = null
  private val image = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    prepareImage(uri)
  }
  private var avatarOwner = 0
  private var avatarRoute: String? = null
  private var capture: String? = null
  private val shot get() = capture?.let { File(File(cacheDir, "avatar"), it) }
  private fun avatarTarget() = chat.signedIn && presenters.avatarSession === chat.profileSession &&
    chat.userId == avatarOwner && activityLayout.currentActivity?.route == avatarRoute
  private val cameraPhoto = registerForActivityResult(ActivityResultContracts.TakePicture()) { saved ->
    val file = shot ?: return@registerForActivityResult
    capture = null
    val profile = activityLayout.currentActivity as? ProfileActivity
    if (saved && null != profile && avatarTarget()) {
      receiveAvatar(FileProvider.getUriForFile(this, "$packageName.avatars", file), file)
    } else {
      file.delete()
    }
  }
  private val cameraPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (avatarTarget()) {
      if (granted) {
        takeAvatar()
      } else {
        Toast.makeText(this, R.string.camera_permission, Toast.LENGTH_SHORT).show()
      }
    }
  }
  private val avatar = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    if (null != uri && avatarTarget()) {
      receiveAvatar(uri)
    }
  }
  private val savePermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    (activityLayout.currentActivity as? QRCodeActivity)?.permissionResult(granted)
  }

  override fun requestSave() {
    if (Build.VERSION_CODES.Q > Build.VERSION.SDK_INT && activityLayout.currentActivity is QRCodeActivity) {
      savePermission.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE)
    }
  }

  private val scanImage = registerForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
    (activityLayout.currentActivity as? ScanActivity)?.receiveImage(uri)
  }

  override fun chooseCode() {
    val page = activityLayout.currentActivity as? ScanActivity ?: return
    try {
      scanImage.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
    } catch (x: Throwable) {
      if (x !is ActivityNotFoundException && x !is SecurityException) {
        throw x
      }
      page.receiveImage(null)
      Toast.makeText(this, R.string.qr_open_error, Toast.LENGTH_SHORT).show()
    }
  }

  private val scanPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) {
    (activityLayout.currentActivity as? ScanActivity)?.permissionResult()
  }

  override fun requestCamera() {
    if (activityLayout.currentActivity is ScanActivity) {
      scanPermission.launch(Manifest.permission.CAMERA)
    }
  }

  private var recordingActivity: ChatActivity? = null
  private val capturePermissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { grants ->
    val activity = recordingActivity ?: return@registerForActivityResult
    recordingActivity = null
    if (activity !== activityLayout.currentActivity) {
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
  private val callPermissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { grants ->
    // Android 17 can still use a public TURN relay when local network access is denied.
    chat.calls.permissionsGranted(grants.isNotEmpty() && grants.all { (permission, granted) ->
      granted || 37 <= Build.VERSION.SDK_INT && Manifest.permission.ACCESS_LOCAL_NETWORK == permission
    })
  }

  private fun prepareCall(): Boolean {
    if (isFinishing || isDestroyed || null != recordingActivity) {
      return false
    }
    return when (val page = activityLayout.currentActivity) {
      is ScanActivity -> false
      is ChatActivity -> page.prepareCall()
      else            -> true
    }
  }

  private val inbox get() = (application as App).inbox
  private var notificationAction: String? = null
  private val securityBanner = SecurityBanner()
  private val notificationPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted && chat.signedIn) {
      inbox.enable(true)
    }
    (activityLayout.currentActivity as? SettingsActivity)?.refreshRows()
  }

  private fun requestNotifications() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      inbox.markAsked()
      notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
  }

  fun toggleNotifications() {
    if (!chat.signedIn) {
      return
    }
    val canPrompt = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      (!inbox.asked || shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS))
    when {
      inbox.permitted -> inbox.enable(!inbox.enabled)
      canPrompt       -> requestNotifications()
      else            -> {
        inbox.enable(true)
        val settings = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, packageName)
        } else {
          android.content.Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.parse("package:$packageName"))
        }
        startActivity(settings)
      }
    }
    (activityLayout.currentActivity as? SettingsActivity)?.refreshRows()
  }

  override fun onNewIntent(intent: android.content.Intent) {
    super.onNewIntent(intent)
    notificationAction = intent.action
  }

  private fun checkNotifications() {
    if (!chat.signedIn || isFinishing || isDestroyed || !lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) {
      return
    }
    if (inbox.enabled && !inbox.permitted && !inbox.asked && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      requestNotifications()
    } else {
      inbox.refresh()
    }
    (activityLayout.currentActivity as? SettingsActivity)?.refreshRows()
  }

  override fun onResume() {
    super.onResume()
    chat.resumed = true
  }

  override fun onPause() {
    securityBanner.dismiss()
    chat.resumed = false
    inbox.paused()
    super.onPause()
  }

  override fun onPostResume() {
    super.onPostResume()
    openCrop()
    val security = inbox.securityTarget(notificationAction)
    val room = inbox.resumed(notificationAction)
    notificationAction = null
    if (null != room && chat.signedIn && !chat.calls.active && prepareCall()) {
      val target = if (0 < room) {
        chat.friendChat(room)
      } else {
        chat.groups.threads[-room]?.let { ChatTarget.Group(it.id, it.name, chat.groups) }
      }
      if ((0 == room || null != target) && target?.route != activityLayout.currentActivity?.route) {
        showRoot()
        if (null != target) {
          currentList()?.openChat(target)
        } else {
          currentList()?.openNotifications(security)
        }
      }
    }
    (activityLayout.currentActivity as? NotificationCenterActivity)?.markViewed()
    stage.post { checkNotifications() }
  }

  private fun showSecurityRequest(id: String) {
    if (chat.calls.active || !chat.resumed || activityLayout.currentActivity is NotificationCenterActivity ||
        activityLayout.currentActivity?.route == RippleRoutes.SECURITY + id) {
      return
    }
    securityBanner.show(stage, activityLayout) {
      if (chat.signedIn && !chat.calls.active && prepareCall() && chat.securityNotices.any { it.id == id && it.pending }) {
        showRoot()
        currentList()?.openNotifications(id)
      }
    }
  }

  private val debugAccess = DebugAccess(this)

  @Suppress("DEPRECATION")
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    avatarOwner = savedInstanceState?.getInt("avatar_owner") ?: 0
    avatarRoute = savedInstanceState?.getString("avatar_route")
    capture = savedInstanceState?.getString("avatar_capture")?.takeIf { File(it).name == it }
    enableEdgeToEdge()
    presenters = lastCustomNonConfigurationInstance as? Presenters ?: Presenters(inbox.servers, inbox.acquire())
    notificationAction = intent?.action
    stage = FrameLayout(this)
    reveal = ThemeReveal(stage)
    setContentView(stage)
    mount(savedInstanceState?.getStringArrayList(RippleRoutes.STATE_KEY).orEmpty(), false)
    EventCenter.languagePreferenceChanged.subscribe(this, ::scheduleConfigurationRefresh)
    // Only the source survives recreation. A fresh prompt must verify the password again.
    val source = savedInstanceState?.getString(DEBUG_PROMPT_SOURCE)
    if (null != source && source == activityLayout.currentActivity?.route) {
      requestDebug()
    }
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackStarted(backEvent: BackEventCompat) {
        (activityLayout.currentActivity as? ChatActivity)?.backGesture(true)
      }

      override fun handleOnBackCancelled() {
        (activityLayout.currentActivity as? ChatActivity)?.backGesture(false)
      }

      override fun handleOnBackPressed() {
        handleOnBackCancelled()
        reveal.cancel()
        val activeChat = activityLayout.currentActivity as? ChatActivity
        if (null != activeChat && activeChat.dismissPreview()) {
          return
        }
        val state = (activityLayout.currentActivity as? BaseActivity<*>)?.actionbar
        if (drawer.closeIfOpen() || (presenters.debug?.saving ?: false)) {
          return
        }
        val dialogs = currentList()
        if (null != dialogs && (dialogs.clearSelection() || dialogs.collapseMenu())) {
          return
        }
        if (null != dialogs && dialogs.actionbar.searchOpen) {
          dialogs.actionbar.handleBack()
          return
        }
        if ((activityLayout.currentActivity as? PasswordSetupActivity)?.busy ?: false) {
          return
        }
        val group = activityLayout.currentActivity as? GroupCreateActivity
        if (null != group) {
          group.back()
          return
        }
        val login = activityLayout.currentActivity as? LoginActivity
        if (null != login && login.consumeBack()) {
          return
        }
        val profile = activityLayout.currentActivity as? ProfileActivity
        if (null != profile && profile.consumeBack()) {
          return
        }
        if (null != activeChat && activeChat.consumeBack()) {
          return
        }
        if (null != state && state.searchOpen) {
          state.handleBack()
        } else if (!activityLayout.onBackPressed()) {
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

  override fun presentMedia(root: View) = mediaWindow.present(root)

  private fun mount(routes: List<String>, openDrawer: Boolean) {
    resources.configuration.let {
      mountedLocales = it.locales
      mountedScreenLayout = it.screenLayout
    }
    mountedPreference = AppCompatDelegate.getApplicationLocales().toLanguageTags()
    val themed = RippleTheme(this)
    val colors = themed.colors
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    controller.isAppearanceLightStatusBars = MaterialColors.isColorLight(colors.container)
    controller.isAppearanceLightNavigationBars = MaterialColors.isColorLight(colors.background)
    bars = ActionbarHost(themed)
    activityLayout = ActivityLayout(themed)
    // The bar and status inset belong to the content behind the modal drawer.
    val header = FrameLayout(themed).apply {
      this.clipChildren = false
      this.clipToPadding = false
      // Elevate the status inset and both pane headers as one uninterrupted surface.
      this.elevation = 3.dpf
      this.setBackgroundColor(colors.container)
      this.addView(bars.bar, MATCH_PARENT, 64.dpi)
    }
    var headerColor = colors.container
    bars.bar.onHeaderColor = { color ->
      if (color != headerColor) {
        headerColor = color
        header.setBackgroundColor(color)
        controller.isAppearanceLightStatusBars = MaterialColors.isColorLight(color)
      }
    }
    val content = object : LinearLayout(themed) {
      override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        if (canvas.isHardwareAccelerated || !header.isShown) {
          return
        }
        // A bitmap canvas omits RenderNode shadows. Paint below the header, inside the drawer scrim.
        val top = header.bottom.toFloat()
        val bottom = top + 2f * header.elevation
        val shade = Paint().apply {
          this.shader = LinearGradient(
            0f, top, 0f, bottom, intArrayOf(0x25000000, 0x12000000, 0x07000000, 0),
            floatArrayOf(0f, .25f, .55f, 1f), Shader.TileMode.CLAMP
          )
        }
        canvas.drawRect(0f, top, width.toFloat(), bottom, shade)
      }
    }.apply {
      this.clipChildren = false
      this.orientation = LinearLayout.VERTICAL
      this.setBackgroundColor(colors.surface)
      this.addView(header, MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
      this.addView(activityLayout, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
    }
    activityLayout.setBackgroundColor(colors.background)
    adaptive = AdaptiveHome(themed, activityLayout, bars.bar, header, content)
    ViewCompat.setOnApplyWindowInsetsListener(adaptive.root) { view, insets ->
      val bars = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      // The chat composer shares one bottom space between the keyboard and the emoji picker.
      val edges = insets.getInsets(if (activityLayout.currentActivity is ChatActivity) { bars } else { bars or WindowInsetsCompat.Type.ime() })
      // The thumbnail must stay at its original window coordinates while the status bar hides.
      val top = maxOf(edges.top, insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.statusBars()).top)
      header.setPadding(0, top, 0, 0)
      adaptive.insets(top)
      view.setPadding(edges.left, 0, edges.right, edges.bottom)
      insets
    }
    drawer = MainDrawer(this, adaptive.root, ::currentList).apply {
      this.onSlide = adaptive::drawerOffset
      this.onLogout = chat::logout
      this.onRequestDebug = ::requestDebug
    }
    activityLayout.onActivityChanged = { activity, forward ->
      ViewCompat.requestApplyInsets(adaptive.root)
      debugAccess.cancel()
      if (activity !is DebugActivity) {
        presenters.clearDebug()
      }
      if (activity !is AvatarCropActivity) {
        presenters.clearCrop()
      }
      val state = (activity as BaseActivity<*>).actionbar
      state.onSearchMode = {
        if (activity === activityLayout.currentActivity || activity === adaptive.list) {
          (activity as? DialogListActivity)?.searchChanged()
          updateDrawer()
        }
      }
      val masterOnly = adaptive.show(activity)
      val sharedBar = if (masterOnly) {
        bars.reset()
        bars.start()
        header.setBackgroundColor(colors.surface)
        headerColor = colors.surface
        false
      } else {
        bars.show(state, forward)
      }
      val sharedDrawer = updateDrawer(forward)
      sharedDrawer || sharedBar || masterOnly
    }
    stage.addView(drawer.root, MATCH_PARENT, MATCH_PARENT)
    mediaWindow = MediaPreviewWindow(window, stage, drawer.root, header)
    bindActivities(routes)
    if (openDrawer) {
      drawer.openImmediately()
    }
    ViewCompat.requestApplyInsets(stage)
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    // Some devices report screenLayout together with the first application locale change.
    if (::stage.isInitialized && configurationChanged()) {
      scheduleConfigurationRefresh()
    }
  }

  private fun configurationChanged() = resources.configuration.let {
    mountedLocales != it.locales || mountedScreenLayout != it.screenLayout
  }

  private fun scheduleConfigurationRefresh() {
    if (configurationPending || isFinishing || isDestroyed || !::activityLayout.isInitialized) {
      return
    }
    configurationPending = true
    activityLayout.afterPageMotion { stage.post(configurationRefresh) }
  }

  private fun refreshConfiguration() {
    configurationPending = false
    if (isFinishing || isDestroyed || !lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) {
      return
    }
    if (!configurationChanged()) {
      val preference = AppCompatDelegate.getApplicationLocales().toLanguageTags()
      if (preference != mountedPreference) {
        mountedPreference = preference
        (activityLayout.lastMatching { it is SettingsActivity } as? SettingsActivity)?.refreshRows()
        (activityLayout.currentActivity as? LanguageActivity)?.refreshRows()
      }
      return
    }
    reveal.cancel()
    val draft = loginForm()?.capture(chat.auth.state)
    remount()
    if (null != draft) {
      loginForm()?.restore(draft, chat.auth.state) ?: draft.clear()
    }
  }

  override fun changePalette(source: View, save: () -> Unit) {
    if (!source.isAttachedToWindow || isFinishing || isDestroyed) {
      return
    }
    reveal.start(source) {
      save()
      remount()
    }
  }

  // Replace localized views together, keeping the window, presenters and transport alive.
  private fun remount() {
    val open = drawer.isVisible()
    val scroll = activityLayout.findViewById<RecyclerView>(R.id.theme_palette)?.layoutManager?.onSaveInstanceState()
    val dialogs = activityLayout.lastMatching { it is DialogListActivity } as? DialogListActivity
    val position = dialogs?.savePosition()
    val routes = activityLayout.routes
    adaptive.reset()
    bars.reset()
    activityLayout.let {
      it.onActivityChanged = null
      it.close()
    }
    bars.bar.onHeaderColor = null
    stage.removeView(drawer.root)
    mount(routes, open)
    if (null != scroll) {
      activityLayout.findViewById<RecyclerView>(R.id.theme_palette)?.layoutManager?.onRestoreInstanceState(scroll)
    }
    if (null != position) {
      val restored = activityLayout.lastMatching { it is DialogListActivity && it.route == dialogs.route }
      (restored as? DialogListActivity)?.restorePosition(position)
    }
    activityLayout.start()
    bars.start()
    adaptive.start()
  }

  private fun updateDrawer(forward: Boolean = false): Boolean {
    val current = activityLayout.currentActivity
    val page = currentList()
    val modal = page?.menuExpanded ?: false
    drawer.coveredByMenu(modal)
    val enabled = null != page && page.allowsDrawer && !page.actionbar.searchOpen && !modal
    val account = if (chat.signedIn) { chat.userId } else { 0 }
    val target = if (forward && current is ProfileActivity && 2 == activityLayout.routes.size) {
      current.actionbar.profileAvatar
    } else {
      null
    }
    return drawer.bind(account, chat.profile(account), enabled, target)
  }

  private fun requestDebug() {
    val source = activityLayout.currentActivity ?: return
    debugAccess.request(activityLayout.context) {
      if (source !== activityLayout.currentActivity) {
        return@request
      }
      when {
        source is LoginActivity && !chat.signedIn -> source.openDebug(newDebugActivity())
        null != currentList() && chat.signedIn    -> currentList()?.openDebug(newDebugActivity())
        else                                      -> return@request
      }
    }
  }

  private fun newDebugActivity(): DebugActivity {
    val presenter = DebugPresenter(presenters.servers, signedIn = chat.signedIn)
    presenters.debug = presenter
    return debugActivity(presenter)
  }

  private fun debugActivity(debug: DebugPresenter) = DebugActivity(debug).apply {
    this.onPickCA = ::selectCA
    this.onProbe = ::probe
    this.onLogout = {
      if (presenters.debug === debug && activityLayout.currentActivity === this && chat.signedIn) {
        chat.logout()
      }
    }
  }

  private fun bindActivities(routes: List<String>) {
    val root = if (chat.signedIn) {
      DialogListActivity(chat, stage, archived = false).apply {
        this.onOpenDrawer = drawer::toggle
        this.onMenuChanged = { updateDrawer() }
        this.onProfileChanged = drawer::updateProfile
        this.onRequestsChanged = drawer::updateRequests
      }
    } else {
      LoginActivity(chat.auth).apply { this.onRequestDebug = ::requestDebug }
    }
    val restored = mutableListOf<VirtualActivity>()
    if (root.route == routes.firstOrNull()) {
      for (route in routes.drop(1)) {
        // An unavailable parent invalidates its descendants, even if a later route is valid on its own.
        val activity = restoreActivity(route, restored.lastOrNull() ?: root) ?: break
        restored.add(activity)
      }
    }
    activityLayout.bind(root, restored)
  }

  private fun restoreActivity(route: String, previous: VirtualActivity): VirtualActivity? {
    return when (route) {
      RippleRoutes.REGISTER      -> if (previous is LoginActivity && !chat.signedIn) { RegisterActivity(chat.auth) } else { null }
      RippleRoutes.RESET         -> if (previous is LoginActivity && !chat.signedIn) { ResetPasswordActivity(chat.auth) } else { null }
      // Only a retained, verified presenter can reopen the debug activity.
      RippleRoutes.DEBUG         -> presenters.debug?.takeIf { it.signedIn == chat.signedIn }?.let(::debugActivity)
      RippleRoutes.CONTACTS      -> if (previous is DialogListActivity) { ContactsActivity(chat) } else { null }
      RippleRoutes.GROUP_CREATE  -> (previous as? DialogListActivity)?.takeIf { chat.signedIn }?.groupCreate()
      RippleRoutes.NOTIFICATIONS -> if (previous is DialogListActivity) { NotificationCenterActivity(chat) } else { null }
      RippleRoutes.SCAN          -> (previous as? DialogListActivity)?.scanner()
      RippleRoutes.ARCHIVED      -> (previous as? DialogListActivity)?.archivePage()
      RippleRoutes.AVATAR_CROP   -> presenters.crop?.takeIf {
        chat.signedIn && chat.userId == it.owner && it.parent == previous.route
      }?.let { AvatarCropActivity(chat, it) }
      RippleRoutes.QR_CODE       -> when (previous) {
        is ProfileActivity     -> previous.qrCode()
        is GroupDetailActivity -> previous.qrCode()
        else                   -> null
      }
      RippleRoutes.SETTINGS      -> SettingsActivity().apply {
        this.chat = this@LauncherActivity.chat.takeIf { it.signedIn }
        this.cache = this.chat?.cache
      }
      RippleRoutes.CACHE         -> (previous as? SettingsActivity)?.cacheActivity()
      RippleRoutes.LANGUAGE      -> (previous as? SettingsActivity)?.languageActivity()
      RippleRoutes.HELP          -> HelpActivity()
      RippleRoutes.ABOUT         -> if (chat.signedIn) { AboutActivity() } else { null }
      RippleRoutes.LICENSES      -> if (chat.signedIn) { LicensesActivity() } else { null }
      RippleRoutes.THEME         -> ThemeActivity()
      else                       -> restoreTarget(route, previous)
    }
  }

  private fun restoreTarget(route: String, previous: VirtualActivity): VirtualActivity? {
    if (!chat.signedIn) {
      return null
    }
    if (route.startsWith(RippleRoutes.SECURITY)) {
      return chat.securityDetail(route.removePrefix(RippleRoutes.SECURITY))
    }
    if (previous is LicensesActivity) {
      return LicenseNotice.fromRoute(route)?.let(::LicenseDetailActivity)
    }
    RippleRoutes.lookupId(route)?.let {
      return if (previous is DialogListActivity) { ContactsActivity(chat).apply { this.initialQuery = it.toString() } } else { null }
    }
    RippleRoutes.directId(route)?.let { id ->
      return chat.friendChat(id)?.let { ChatActivity(chat, it) }
    }
    RippleRoutes.profileId(route)?.let { id ->
      val origin = when (previous) {
        is ChatActivity        -> previous.profileOrigin
        is GroupDetailActivity -> ProfileOrigin.GROUP
        is ContactsActivity    -> ProfileOrigin.CONTACTS
        is DialogListActivity  -> ProfileOrigin.DRAWER
        else                   -> return null
      }
      return ProfileActivity(id, chat, origin)
    }
    RippleRoutes.groupEditId(route)?.let {
      return (previous as? GroupDetailActivity)?.takeIf { details -> details.route == RippleRoutes.groupDetails(it) }?.editor()
    }
    RippleRoutes.groupDetailsId(route)?.let { return (previous as? ChatActivity)?.groupDetails(it) }
    val id = RippleRoutes.groupChatId(route) ?: return null
    val group = chat.selectedGroup?.takeIf { it.id == id } ?: return null
    return ChatActivity(chat, group)
  }

  private fun showRoot() {
    securityBanner.dismiss()
    if (chat.signedIn) {
      stage.post { checkNotifications() }
    }
    imageActivity = null
    presenters.avatarSession = null
    presenters.clearCrop()
    reveal.cancel()
    WindowCompat.getInsetsController(window, activityLayout).hide(WindowInsetsCompat.Type.ime())
    adaptive.reset()
    bars.reset()
    activityLayout.close()
    bindActivities(emptyList())
    activityLayout.start()
    bars.start()
    adaptive.start()
  }

  private fun receiveAvatar(uri: Uri, file: File? = null) {
    val parent = activityLayout.currentActivity
    if (parent !is ProfileActivity && parent !is GroupCreateActivity) {
      file?.delete()
      return
    }
    presenters.clearCrop()
    presenters.crop = AvatarCropPresenter(chat, chat.userId, parent.route, parent is GroupCreateActivity, applicationContext.contentResolver, uri, file)
    // A picker result may arrive inside super.onStart(), before the virtual stack is started.
    if (androidx.lifecycle.Lifecycle.State.RESUMED == lifecycle.currentState) {
      openCrop()
    }
  }

  private fun openCrop() {
    val crop = presenters.crop ?: return
    val parent = activityLayout.currentActivity
    if (parent is AvatarCropActivity) {
      return
    }
    if (chat.signedIn && chat.userId == crop.owner && parent?.route == crop.parent) {
      val page = AvatarCropActivity(chat, crop)
      when (parent) {
        is ProfileActivity     -> parent.cropAvatar(page)
        is GroupCreateActivity -> parent.cropAvatar(page)
      }
    }
    if (activityLayout.currentActivity !is AvatarCropActivity) {
      presenters.clearCrop()
    }
  }

  override fun chooseAvatar() {
    val activity = activityLayout.currentActivity
    if (!chat.signedIn || (activity !is ProfileActivity && activity !is GroupCreateActivity)) {
      return
    }
    avatarOwner = chat.userId
    presenters.avatarSession = chat.profileSession
    avatarRoute = activity.route
    if (activity is GroupCreateActivity) {
      galleryAvatar()
      return
    }
    rippleDialog(activityLayout.context)
      .setTitle(R.string.profile_change_photo)
      .setItems(arrayOf(getString(R.string.photo_camera), getString(R.string.photo_gallery))) { _, index ->
        if (avatarTarget()) {
          when {
            1 == index                                                                           -> galleryAvatar()
            PackageManager.PERMISSION_GRANTED == checkSelfPermission(Manifest.permission.CAMERA) -> takeAvatar()
            else                                                                                 -> cameraPermission.launch(Manifest.permission.CAMERA)
          }
        }
      }.show()
  }

  private fun takeAvatar() {
    try {
      val directory = File(cacheDir, "avatar").apply { this.mkdirs() }
      val image = File.createTempFile("profile-", ".jpg", directory)
      capture = image.name
      cameraPhoto.launch(FileProvider.getUriForFile(this, "$packageName.avatars", image))
    } catch (x: Throwable) {
      shot?.delete()
      capture = null
      Toast.makeText(this, R.string.qr_camera_error, Toast.LENGTH_SHORT).show()
    }
  }

  private fun galleryAvatar() {
    try {
      avatar.launch(arrayOf("image/*"))
    } catch (x: Throwable) {
      if (x !is ActivityNotFoundException && x !is SecurityException) {
        throw x
      }
      Toast.makeText(this, R.string.media_invalid, Toast.LENGTH_SHORT).show()
    }
  }

  override fun chooseMedia(choice: MediaChoice) {
    if (activityLayout.currentActivity !is ChatActivity || !chat.signedIn) {
      return
    }
    try {
      when (choice) {
        MediaChoice.IMAGE                    -> {
          imageActivity = activityLayout.currentActivity as? ChatActivity
          image.launch(arrayOf("image/*"))
        }
        MediaChoice.VOICE, MediaChoice.VIDEO -> {
          recordingActivity = activityLayout.currentActivity as? ChatActivity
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
      imageActivity = null
      Toast.makeText(this, R.string.media_invalid, Toast.LENGTH_SHORT).show()
    }
  }

  private fun prepareImage(uri: Uri?) {
    val origin = imageActivity
    imageActivity = null
    if (null != uri && null != origin && activityLayout.currentActivity === origin && chat.signedIn) {
      val resolver = applicationContext.contentResolver
      chat.prepareAttachment { ChatAttachment.readImage(resolver, uri) }
    }
  }

  private fun selectCA() {
    if (activityLayout.currentActivity !is DebugActivity || chat.signedIn) {
      return
    }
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
    val debug = presenters.debug ?: return
    if (activityLayout.currentActivity !is DebugActivity || debug.signedIn != chat.signedIn) {
      return
    }
    val granted = 37 > Build.VERSION.SDK_INT ||
      PackageManager.PERMISSION_GRANTED == checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK)
    debug.test({ network.launch(Manifest.permission.ACCESS_LOCAL_NETWORK) }, granted)
  }

  private fun loginForm() = when (val activity = activityLayout.currentActivity) {
    is LoginActivity         -> activity.form
    is PasswordSetupActivity -> activity.form
    else                     -> null
  }

  override fun onStart() {
    super.onStart()
    scheduleConfigurationRefresh()
    chat.calls.attach(this, ::prepareCall) { callPermissions.launch(it) }
    chat.onSecurityRequest = ::showSecurityRequest
    chat.start(::showRoot)
    if (chat.signedIn != (RippleRoutes.DIALOGS == activityLayout.routes.firstOrNull())) {
      showRoot()
    } else {
      activityLayout.start()
      bars.start()
      adaptive.start()
    }
    presenters.draft?.let { draft ->
      presenters.draft = null
      loginForm()?.restore(draft, chat.auth.state) ?: draft.clear()
    }
  }

  override fun onStop() {
    chat.onSecurityRequest = null
    chat.calls.detach(isChangingConfigurations && !isFinishing)
    recordingActivity = null
    reveal.cancel()
    adaptive.stop()
    bars.stop()
    chat.stop()
    activityLayout.stop()
    stage.removeCallbacks(configurationRefresh)
    configurationPending = false
    super.onStop()
  }

  override fun onSaveInstanceState(outState: Bundle) {
    outState.putInt("avatar_owner", avatarOwner)
    outState.putString("avatar_route", avatarRoute)
    outState.putString("avatar_capture", capture)
    outState.putStringArrayList(RippleRoutes.STATE_KEY, ArrayList(activityLayout.routes))
    if (debugAccess.requested) {
      outState.putString(DEBUG_PROMPT_SOURCE, activityLayout.currentActivity?.route)
    }
    super.onSaveInstanceState(outState)
  }

  // Retain the in-flight request, never views or the previous Activity context.
  @Suppress("OVERRIDE_DEPRECATION")
  override fun onRetainCustomNonConfigurationInstance(): Any {
    presenters.draft?.clear()
    presenters.draft = loginForm()?.capture(chat.auth.state)
    return presenters
  }

  override fun onDestroy() {
    debugAccess.cancel()
    adaptive.reset()
    bars.reset()
    activityLayout.let {
      it.onActivityChanged = null
      it.close()
    }
    if (!isChangingConfigurations) {
      presenters.draft?.clear()
      presenters.clearDebug()
      presenters.clearCrop()
      inbox.release()
    }
    super.onDestroy()
  }
}
