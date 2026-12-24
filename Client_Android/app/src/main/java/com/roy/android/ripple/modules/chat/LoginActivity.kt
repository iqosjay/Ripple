package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import android.text.InputFilter
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.Space
import android.widget.TextView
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
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.debug.DebugVersion
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.milliseconds

internal class LoginActivity(override val presenter: ChatPresenter, private val requestDebug: () -> Unit) :
  BaseActivity<ChatPresenter>(), ChatPresenter.LoginView {
  override val route = RippleRoutes.LOGIN
  override val titleRes = R.string.app_name

  private lateinit var intro: TextView
  private lateinit var emailField: TextInputLayout
  private lateinit var email: TextInputEditText
  private lateinit var mode: MaterialButton
  private lateinit var accounts: RadioGroup
  private lateinit var alice: MaterialRadioButton
  private lateinit var bob: MaterialRadioButton
  private lateinit var server: TextView
  private lateinit var version: DebugVersion
  private lateinit var hint: TextView
  private lateinit var field: TextInputLayout
  private lateinit var code: TextInputEditText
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

  private fun confirm() {
    val value = code.text.let {
      val entered = it.toString()
      it?.clear()
      entered
    }
    presenter.verify(value)
  }

  override fun createBody(): View {
    val colors = context.palette()
    val padding = context.dp(24)
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(padding, padding, padding, padding)
    }
    fun row(view: View, gap: Int) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = context.dp(gap)
      })
    }

    row(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Headline5)
      this.setText(R.string.login_title)
    }, 8)
    intro = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(colors.muted)
    }
    row(intro, 12)
    emailField = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.login_email)
    }
    email = TextInputEditText(emailField.context).apply {
      this.isSaveEnabled = false
      this.setSingleLine()
      this.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
      this.imeOptions = EditorInfo.IME_ACTION_DONE
      this.doAfterTextChanged { presenter.editEmail(it.toString()) }
      this.setOnEditorActionListener { _, action, _ ->
        if (EditorInfo.IME_ACTION_DONE == action) {
          if (field.isVisible) {
            code.requestFocus()
          } else {
            presenter.requestCode()
          }
          true
        } else {
          false
        }
      }
    }
    emailField.addView(email, MATCH_PARENT, WRAP_CONTENT)
    row(emailField, 16)

    accounts = RadioGroup(context).apply { this.orientation = RadioGroup.HORIZONTAL }
    fun choice(account: DemoAccount) = MaterialRadioButton(context).apply {
      this.id = View.generateViewId()
      this.minHeight = context.dp(48)
      this.setText(account.label)
      accounts.addView(this, RadioGroup.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    alice = choice(DemoAccount.ALICE)
    bob = choice(DemoAccount.BOB)
    accounts.setOnCheckedChangeListener { _, id -> presenter.select(if (alice.id == id) { DemoAccount.ALICE } else { DemoAccount.BOB }) }
    row(accounts, 12)
    server = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
      this.setTextColor(colors.muted)
    }
    row(server, 12)
    hint = TextView(context).apply {
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(hint, 20)
    field = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.login_code)
      this.isVisible = false
    }
    code = TextInputEditText(field.context).apply {
      this.isSaveEnabled = false
      this.inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
      this.filters = arrayOf(InputFilter.LengthFilter(6))
      this.imeOptions = EditorInfo.IME_ACTION_DONE
      this.setOnEditorActionListener { _, action, _ ->
        if (EditorInfo.IME_ACTION_DONE == action) {
          confirm()
          true
        } else {
          false
        }
      }
    }
    field.addView(code, MATCH_PARENT, WRAP_CONTENT)
    row(field, 12)
    submit = MaterialButton(context)
    row(submit, 16)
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
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.setTextColor(colors.muted)
    }
    row(status, 8)
    mode = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle)
    row(mode, 12)
    version = DebugVersion(context, requestDebug)
    content.let {
      it.addView(Space(context), LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      it.addView(version.label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.END
      })
    }
    return ScrollView(context).apply {
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() = presenter.attachLogin(this)
  override fun onStop() {
    countdown?.cancel()
    countdown = null
    code.text?.clear()
    version.reset()
    presenter.detachLogin(this)
  }

  override fun render(state: LoginState) {
    val demo = null != state.selected
    intro.setText(when {
      !demo            -> R.string.login_intro
      state.hostedDemo -> R.string.login_hosted_intro
      else             -> R.string.login_demo_intro
    })
    mode.let {
      it.setText(if (demo) { R.string.login_use_email } else { R.string.login_use_demo })
      it.setOnClickListener { presenter.select(if (demo) { null } else { DemoAccount.ALICE }) }
    }
    emailField.isVisible = !demo
    if (email.text.toString() != state.email) {
      email.setText(state.email)
    }
    accounts.isVisible = demo
    if (demo) {
      accounts.check(if (DemoAccount.ALICE == state.selected) { alice.id } else { bob.id })
    }
    actionbar.actionEnabled = !state.busy
    listOf(version.label, alice, bob, mode, email, code).forEach { it.isEnabled = !state.busy }
    server.text = state.server?.let { context.getString(R.string.login_endpoint, it) } ?: context.getString(R.string.login_setup)
    hint.setText(when {
      !demo            -> R.string.login_instructions
      state.hostedDemo -> R.string.login_hosted_instructions
      else             -> R.string.login_demo_instructions
    })
    hint.isVisible = state.challenge
    val focusCode = !field.isVisible && state.challenge
    field.isVisible = state.challenge
    if (!state.challenge) {
      code.text?.clear()
    } else if (focusCode) {
      code.requestFocus()
    }
    submit.let {
      it.isEnabled = !state.busy && null != state.server
      it.setText(if (state.challenge) { R.string.login_confirm } else { R.string.login_request })
      it.setOnClickListener {
        if (state.challenge) {
          confirm()
        } else {
          presenter.requestCode()
        }
      }
    }
    resend.isVisible = state.challenge
    countdown?.cancel()
    countdown = context.themeHost().lifecycleScope.launch {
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
