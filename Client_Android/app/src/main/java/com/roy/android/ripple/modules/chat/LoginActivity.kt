package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.Space
import android.widget.TextView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.doOnLayout
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.lifecycleScope
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.radiobutton.MaterialRadioButton
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.connection.HostedServer
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.debug.DebugVersion
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.MenuDrawable
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.milliseconds

internal class LoginActivity(override val presenter: ChatPresenter, private val requestDebug: () -> Unit) :
  BaseActivity<ChatPresenter>(), ChatPresenter.LoginView {
  override val route = RippleRoutes.LOGIN
  override val titleRes = R.string.login_title

  private lateinit var illustration: ImageView
  private lateinit var heading: TextView
  private var started = false
  private var verifying = false

  private lateinit var intro: TextView
  private lateinit var emailField: TextInputLayout
  private lateinit var email: TextInputEditText
  private lateinit var password: PasswordField
  private lateinit var register: MaterialButton
  private lateinit var mode: MaterialButton
  private lateinit var accounts: RadioGroup
  private lateinit var alice: MaterialRadioButton
  private lateinit var bob: MaterialRadioButton
  private lateinit var server: TextView
  private lateinit var version: DebugVersion
  private lateinit var hint: TextView
  private lateinit var code: LoginCodeInput
  private lateinit var submit: MaterialButton
  private lateinit var resend: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  private lateinit var status: TextView
  private var countdown: Job? = null

  override fun configureActionbar() {
    actionbar.action(R.id.bar_action, R.drawable.ic_settings, context.getString(R.string.settings_title)) {
      presentActivity(SettingsActivity())
    }
  }

  fun openDebug(activity: DebugActivity) {
    presenter.resetChallenge()
    presentActivity(activity)
  }

  fun consumeBack(): Boolean {
    if (!verifying) {
      return false
    }
    if (code.isEnabled) {
      WindowCompat.getInsetsController(context.themeHost().window, code).hide(WindowInsetsCompat.Type.ime())
      presenter.returnToAccounts()
    }
    return true
  }

  private fun confirm() {
    if (!submit.isEnabled || !verifying) {
      return
    }
    val value = code.text.let {
      val entered = it.toString()
      it?.clear()
      entered
    }
    presenter.verify(value)
  }

  override fun createBody(): View {
    val colors = context.palette()
    val padding = 28.dpi
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(padding, 32.dpi, padding, 8.dpi)
      this.gravity = Gravity.CENTER_HORIZONTAL
    }
    fun row(view: View, gap: Int) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = gap.dpi
      })
    }

    illustration = ImageView(context).apply {
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    content.addView(illustration, 78.dpi, 78.dpi)
    heading = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.textSize = 24f
      this.typeface = Typeface.DEFAULT_BOLD
      this.setTextColor(colors.text)
    }
    row(heading, 16)
    intro = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.textSize = 15f
      this.setTextColor(colors.muted)
    }
    row(intro, 12)
    emailField = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.login_email)
      this.boxBackgroundMode = TextInputLayout.BOX_BACKGROUND_NONE
    }
    email = TextInputEditText(emailField.context).apply {
      this.isSaveEnabled = false
      this.setSingleLine()
      this.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
      this.imeOptions = EditorInfo.IME_ACTION_NEXT
      this.doAfterTextChanged {
        password.input.text?.clear()
        presenter.editEmail(it.toString())
      }
      this.setOnEditorActionListener { _, action, _ ->
        EditorInfo.IME_ACTION_NEXT == action && password.input.requestFocus()
      }
    }
    emailField.addView(email, MATCH_PARENT, WRAP_CONTENT)
    row(emailField, 24)
    password = PasswordField(context, R.string.login_password, false)
    password.input.setOnEditorActionListener { _, action, _ ->
      if (EditorInfo.IME_ACTION_DONE == action && submit.isEnabled) {
        submit.performClick()
      } else {
        false
      }
    }
    row(password.layout, 8)

    accounts = RadioGroup(context).apply { this.orientation = RadioGroup.HORIZONTAL }
    fun choice(account: DemoAccount) = MaterialRadioButton(context).apply {
      this.id = View.generateViewId()
      this.minHeight = 48.dpi
      this.setText(account.label)
      accounts.addView(this, RadioGroup.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    alice = choice(DemoAccount.ALICE)
    bob = choice(DemoAccount.BOB)
    accounts.setOnCheckedChangeListener { _, id -> presenter.select(if (alice.id == id) { DemoAccount.ALICE } else { DemoAccount.BOB }) }
    row(accounts, 18)
    server = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
      this.setTextColor(colors.muted)
    }
    row(server, 12)
    hint = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.setTextColor(colors.muted)
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(hint, 8)
    code = LoginCodeInput(context).apply {
      this.isVisible = false
      this.doAfterTextChanged {
        if (verifying) {
          submit.isEnabled = this.isEnabled && 6 == it?.length
        }
      }
      this.setOnEditorActionListener { _, action, _ ->
        if (EditorInfo.IME_ACTION_DONE == action) {
          confirm()
          true
        } else {
          false
        }
      }
    }
    row(code, 24)
    submit = MaterialButton(context).apply {
      this.minHeight = 58.dpi
      this.cornerRadius = 5.dpi
      this.isAllCaps = false
      this.textSize = 16f
      this.setOnClickListener {
        when {
          verifying                 -> confirm()
          password.layout.isVisible -> presenter.signIn(password.input.text ?: "")
          else                      -> presenter.requestCode()
        }
      }
    }
    row(submit, 20)
    register = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.register_title)
      this.setOnClickListener {
        presenter.resetChallenge()
        presentActivity(RegisterActivity(presenter))
      }
    }
    row(register, 0)
    resend = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.login_resend)
      this.setOnClickListener {
        code.text?.clear()
        presenter.requestCode()
      }
    }
    row(resend, 0)
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.setIndicatorColor(colors.actionIcon)
    }
    row(progress, 8)
    status = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setTextColor(colors.muted)
    }
    row(status, 8)
    mode = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle)
    row(mode, 4)
    version = DebugVersion(context, requestDebug)
    content.let {
      it.addView(Space(context), LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      it.addView(version.label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.CENTER_HORIZONTAL
      })
    }
    return ScrollView(context).apply {
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() {
    started = true
    presenter.attachLogin(this)
    presenter.resumeSignIn()?.let { value ->
      // TextView.setText(char[]) can retain its buffer. Copy into the editable before wiping it.
      password.input.setText(value.concatToString())
      value.fill('\u0000')
      status.setText(R.string.registration_done)
      status.isVisible = true
    }
  }

  override fun onStop() {
    started = false
    countdown?.cancel()
    countdown = null
    code.text?.clear()
    password.input.text?.clear()
    version.reset()
    presenter.detachLogin(this)
  }

  override fun render(state: LoginState) {
    val demo = null != state.selected
    val challenge = demo && state.challenge
    val focusCode = challenge && !state.busy && (!verifying || !code.isEnabled)
    if (verifying != challenge) {
      verifying = challenge
      if (verifying) {
        actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.login_return)) { consumeBack() }
      } else {
        actionbar.clearNavigation()
      }
    }
    illustration.let {
      it.setImageResource(if (verifying) { R.drawable.ic_login_letter } else { R.drawable.ic_ripple })
      if (verifying) {
        it.background = null
        it.setColorFilter(context.palette().muted)
      } else {
        it.clearColorFilter()
        it.background = GradientDrawable(
          GradientDrawable.Orientation.TOP_BOTTOM,
          intArrayOf(0xFFAC74FF.toInt(), 0xFF8242E7.toInt())
        ).apply { this.cornerRadius = 19.dpf }
      }
    }
    heading.setText(if (verifying) { R.string.login_enter_code } else { R.string.app_brand })
    intro.text = when {
      verifying        -> state.selected?.let { context.getString(it.label) } ?: state.address
      !demo            -> context.getString(R.string.login_intro)
      state.hostedDemo -> context.getString(R.string.login_hosted_intro)
      else             -> context.getString(R.string.login_demo_intro)
    }
    mode.let {
      it.isVisible = !verifying
      it.setText(if (demo) { R.string.login_use_email } else { R.string.login_use_demo })
      it.setOnClickListener { presenter.select(if (demo) { null } else { DemoAccount.ALICE }) }
    }
    emailField.isVisible = !demo
    password.layout.isVisible = !demo
    register.isVisible = !demo
    register.isEnabled = !state.busy
    password.layout.isEnabled = !state.busy
    if (demo) {
      password.input.text?.clear()
    }
    if (email.text.toString() != state.email) {
      email.setText(state.email)
    }
    accounts.isVisible = demo && !verifying
    if (demo) {
      accounts.check(if (DemoAccount.ALICE == state.selected) { alice.id } else { bob.id })
    }
    actionbar.actionEnabled = !state.busy
    listOf(version.label, alice, bob, mode, email, code).forEach { it.isEnabled = !state.busy }
    server.isVisible = !verifying && !state.hostedDemo && HostedServer.EMAIL_ADDRESS != state.server
    server.text = state.server?.let { context.getString(R.string.login_endpoint, it) } ?: context.getString(R.string.login_setup)
    hint.setText(when {
      !demo            -> R.string.login_instructions
      state.hostedDemo -> R.string.login_hosted_instructions
      else             -> R.string.login_demo_instructions
    })
    hint.isVisible = verifying
    code.isVisible = verifying
    if (!verifying) {
      code.text?.clear()
    } else if (focusCode) {
      code.doOnLayout { field ->
        if (started && verifying && field.isAttachedToWindow && field.requestFocus()) {
          WindowCompat.getInsetsController(context.themeHost().window, field).show(WindowInsetsCompat.Type.ime())
        }
      }
    }
    submit.isEnabled = !state.busy && null != state.server && (!verifying || 6 == code.length())
    submit.setText(if (verifying || !demo) { R.string.login_confirm } else { R.string.login_request })
    resend.isVisible = challenge
    countdown?.cancel()
    countdown = context.themeHost().lifecycleScope.launch {
      if (!demo) {
        return@launch
      }
      val button = if (state.challenge) { resend } else { submit }
      while (true) {
        val remaining = state.remainingMs(SystemClock.elapsedRealtime())
        button.isEnabled = !state.busy && null != state.server && 0L == remaining
        if (0L == remaining) {
          button.setText(if (state.challenge) { R.string.login_resend } else { R.string.login_request })
          break
        }
        button.text = context.getString(R.string.login_countdown, (remaining + 999L) / 1000L)
        delay(((remaining - 1L) % 1000L + 1L).milliseconds)
      }
    }
    progress.isVisible = state.busy
    status.let {
      it.isVisible = 0 != state.status
      if (0 != state.status) {
        it.setText(state.status)
      }
    }
  }
}
