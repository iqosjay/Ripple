package com.roy.android.ripple.modules.chat

import android.os.SystemClock
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.lifecycleScope
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.MenuDrawable
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.milliseconds

internal class RegisterActivity(override val presenter: ChatPresenter) : BaseActivity<ChatPresenter>(), ChatPresenter.LoginView {
  override val route = RippleRoutes.REGISTER
  override val titleRes = R.string.register_title

  private lateinit var email: TextInputEditText
  private lateinit var password: PasswordField
  private lateinit var confirmation: PasswordField
  private lateinit var code: LoginCodeInput
  private lateinit var request: MaterialButton
  private lateinit var submit: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  private lateinit var status: TextView
  private var countdown: Job? = null
  private var started = false
  private var previous: LoginChallenge? = null
  var busy = false
    private set

  private val returnToLogin = Runnable {
    if (started && submit.isAttachedToWindow) {
      WindowCompat.getInsetsController(context.themeHost().window, submit).hide(WindowInsetsCompat.Type.ime())
      finish()
    }
  }

  override fun configureActionbar() {
    actionbar.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.login_return)) {
      if (!busy) {
        finish()
      }
    }
  }

  override fun createBody(): View {
    val colors = context.palette()
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(28.dpi, 18.dpi, 28.dpi, 20.dpi)
    }
    fun row(view: View, gap: Int = 8) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = gap.dpi
      })
    }
    row(TextView(context).apply {
      this.setText(R.string.register_intro)
      this.textSize = 16f
      this.setTextColor(colors.text)
    })
    val field = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.login_email)
      this.boxBackgroundMode = TextInputLayout.BOX_BACKGROUND_NONE
    }
    email = TextInputEditText(field.context).apply {
      this.isSaveEnabled = false
      this.setSingleLine()
      this.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
      this.imeOptions = EditorInfo.IME_ACTION_NEXT
      this.doAfterTextChanged { presenter.editEmail(it.toString()) }
    }
    field.addView(email, MATCH_PARENT, WRAP_CONTENT)
    row(field)
    password = PasswordField(context, R.string.login_password, true)
    confirmation = PasswordField(context, R.string.register_repeat, false)
    row(password.layout)
    row(confirmation.layout)
    row(TextView(context).apply {
      this.setText(R.string.register_rules)
      this.setTextColor(colors.muted)
    }, 0)
    request = MaterialButton(context, null, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.isAllCaps = false
      this.setOnClickListener { presenter.requestCode() }
    }
    row(request)
    code = LoginCodeInput(context).apply {
      this.isSaveEnabled = false
      this.doAfterTextChanged { updateSubmit() }
      this.setOnEditorActionListener { _, action, _ ->
        EditorInfo.IME_ACTION_DONE == action && submit.isEnabled && submit.performClick()
      }
    }
    row(code)
    submit = MaterialButton(context).apply {
      this.setText(R.string.register_submit)
      this.minHeight = 56.dpi
      this.cornerRadius = 5.dpi
      this.isAllCaps = false
      this.setOnClickListener {
        presenter.register(code.text.toString(), password.input.text ?: "", confirmation.input.text ?: "")
      }
    }
    row(submit, 12)
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.setIndicatorColor(colors.actionIcon)
    }
    row(progress)
    status = TextView(context).apply {
      this.setTextColor(colors.muted)
      this.gravity = Gravity.CENTER
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(status)
    return ScrollView(context).apply {
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  private fun updateSubmit() {
    submit.isEnabled = !busy && null != previous && 6 == code.length()
  }

  override fun onStart() {
    started = true
    presenter.attachLogin(this)
  }

  override fun onStop() {
    started = false
    submit.removeCallbacks(returnToLogin)
    countdown?.cancel()
    countdown = null
    presenter.detachLogin(this)
  }

  override fun onDestroy() {
    password.input.text?.clear()
    confirmation.input.text?.clear()
    code.text?.clear()
  }

  override fun render(state: LoginState) {
    if (null != state.selected || R.string.registration_done == state.status) {
      submit.removeCallbacks(returnToLogin)
      submit.post(returnToLogin)
      return
    }
    busy = state.busy
    if (state.email != email.text.toString()) {
      email.setText(state.email)
    }
    email.isEnabled = !busy
    password.layout.isEnabled = !busy
    confirmation.layout.isEnabled = !busy
    progress.isVisible = busy
    code.isEnabled = !busy
    code.isVisible = state.challenge
    if (previous !== state.pending) {
      previous = state.pending
      code.text?.clear()
      if (state.challenge && started) {
        code.requestFocus()
      }
    }
    updateSubmit()
    status.isVisible = 0 != state.status
    if (0 != state.status) {
      status.setText(state.status)
    }
    countdown?.cancel()
    countdown = context.themeHost().lifecycleScope.launch {
      while (true) {
        val remaining = state.remainingMs(SystemClock.elapsedRealtime())
        request.isEnabled = !state.busy && null != state.server && 0L == remaining
        if (0L == remaining) {
          request.setText(if (state.challenge) { R.string.login_resend } else { R.string.register_request })
          break
        }
        request.text = context.getString(R.string.login_countdown, (remaining + 999L) / 1000L)
        delay(((remaining - 1L) % 1000L + 1L).milliseconds)
      }
    }
  }
}
