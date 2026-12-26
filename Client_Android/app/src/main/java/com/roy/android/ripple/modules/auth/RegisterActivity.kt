package com.roy.android.ripple.modules.auth

import android.os.SystemClock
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
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi
import com.roy.android.ripple.widgets.MenuDrawable
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal class RegisterActivity(override val presenter: LoginPresenter) : BaseActivity<LoginPresenter>(), LoginPresenter.View {
  override val route = RippleRoutes.REGISTER
  override val titleRes = R.string.register_title

  private lateinit var request: MaterialButton
  private lateinit var submit: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  lateinit var form: LoginForm
    private set
  private val code get() = form.code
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
      this.setPadding(24.dpi, 16.dpi, 24.dpi, 20.dpi)
    }
    fun row(view: View, gap: Int = 8) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = gap.dpi
      })
    }
    row(TextView(context).apply {
      this.setText(R.string.register_intro)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.setTextColor(colors.text)
    })
    form = LoginForm(context, presenter, registering = true)
    row(form.email.layout, 16)
    row(form.password.layout, 12)
    row(checkNotNull(form.confirmation).layout, 12)
    request = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.isAllCaps = false
      this.setOnClickListener { presenter.requestCode() }
    }
    row(request)
    code.run {
      this.doAfterTextChanged { updateSubmit() }
      this.setOnEditorActionListener { _, action, _ ->
        EditorInfo.IME_ACTION_DONE == action && submit.isEnabled && submit.performClick()
      }
    }
    row(code)
    row(form.codeError, 4)
    submit = rippleButton(context).apply {
      this.setText(R.string.register_submit)
      this.minHeight = 56.dpi
      this.isAllCaps = false
      this.setOnClickListener {
        presenter.register(code.text.toString(), form.password.input.text ?: "", form.confirmation?.input?.text ?: "")
      }
    }
    row(submit, 12)
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.setIndicatorColor(colors.actionIcon)
    }
    row(progress)
    row(form.status)
    return ScrollView(context).apply {
      this.trackBar()
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  private fun updateSubmit() {
    submit.isEnabled = !busy && null != previous && code.complete
  }

  override fun onStart() {
    started = true
    presenter.attach(this)
  }

  override fun onStop() {
    started = false
    submit.removeCallbacks(returnToLogin)
    countdown?.cancel()
    countdown = null
    presenter.detach(this)
  }

  override fun onDestroy() {
    form.clear()
  }

  override fun render(state: LoginState) {
    if (R.string.registration_done == state.status) {
      submit.removeCallbacks(returnToLogin)
      submit.post(returnToLogin)
      return
    }
    busy = state.busy
    progress.isVisible = busy
    code.isVisible = state.challenge
    form.render(state)
    if (previous !== state.pending) {
      previous = state.pending
      code.text?.clear()
      if (state.challenge && started) {
        code.requestFocus()
      }
    }
    updateSubmit()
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
