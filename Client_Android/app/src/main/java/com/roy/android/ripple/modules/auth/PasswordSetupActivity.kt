package com.roy.android.ripple.modules.auth

import android.os.SystemClock
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.doOnPreDraw
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.lifecycleScope
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.roy.android.ripple.R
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

// When the window is too short, preserve the whole outline before reserving the keyboard gap.
internal fun registrationScrollY(top: Int, bottom: Int, viewport: Int, gap: Int): Int =
  (bottom + gap - viewport).coerceIn(0, top.coerceAtLeast(0))

internal abstract class PasswordSetupActivity(
  override val presenter: LoginPresenter,
  private val purpose: PasswordPurpose
) : BaseActivity<LoginPresenter>(), LoginPresenter.View {
  private val reset = PasswordPurpose.RESET == purpose

  private lateinit var request: MaterialButton
  private lateinit var deliveryHint: TextView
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
      // The row moves slightly into the side padding when a code is rejected.
      this.clipToPadding = false
      this.setPadding(24.dpi, 16.dpi, 24.dpi, 20.dpi)
    }
    fun row(view: View, gap: Int = 8) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = gap.dpi
      })
    }
    row(TextView(context).apply {
      this.setText(if (reset) { R.string.password_reset_intro } else { R.string.register_intro })
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.setTextColor(colors.text)
    })
    form = LoginForm(context, presenter, purpose)
    row(form.email.layout, 16)
    row(form.password.layout, 12)
    row(checkNotNull(form.confirmation).layout, 12)
    request = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.isAllCaps = false
      this.setOnClickListener { presenter.requestCode() }
    }
    row(request)
    deliveryHint = TextView(context).apply {
      this.setText(R.string.password_reset_sent)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setTextColor(colors.muted)
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
      this.isVisible = false
    }
    row(deliveryHint, 4)
    code.run {
      this.doAfterTextChanged { updateSubmit() }
      this.setOnEditorActionListener { _, action, _ ->
        EditorInfo.IME_ACTION_DONE == action && submit.isEnabled && submit.performClick()
      }
    }
    row(code)
    row(form.codeError, 4)
    submit = rippleButton(context).apply {
      this.setText(if (reset) { R.string.password_reset_title } else { R.string.register_submit })
      this.minHeight = 56.dpi
      this.isAllCaps = false
      this.setOnClickListener {
        presenter.setPassword(code.text.toString(), form.password.input.text ?: "", form.confirmation?.input?.text ?: "")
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
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
      this.followCode()
    }
  }

  private fun ScrollView.followCode() {
    val editor = code
    val gap = 24.dpi
    val ime = WindowInsetsCompat.Type.ime()
    var showing = false
    fun align() {
      if (!started || !editor.isFocused || !editor.isShown || 0 >= height) {
        return
      }
      val insets = ViewCompat.getRootWindowInsets(this) ?: return
      if (!insets.isVisible(ime)) {
        return
      }
      // The host already ends this viewport at the IME. Use content coordinates, not the caret.
      val inset = editor.outlineInset
      val target = registrationScrollY(editor.top + inset, editor.bottom - inset, height, gap)
      scrollTo(0, target)
    }
    val geometry = View.OnLayoutChangeListener { _, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
      if (left != oldLeft || right != oldRight || top != oldTop || bottom != oldBottom) {
        align()
      }
    }
    addOnLayoutChangeListener(geometry)
    editor.addOnLayoutChangeListener(geometry)
    ViewCompat.setOnApplyWindowInsetsListener(this) { _, insets ->
      // A floating keyboard may change visibility without changing the viewport height.
      val visible = insets.isVisible(ime)
      if (visible && !showing && editor.isFocused) {
        doOnPreDraw { align() }
      }
      showing = visible
      insets
    }
    editor.setOnFocusChangeListener { _, focused ->
      // ScrollView otherwise finishes its caret-only animation after our final layout.
      isSmoothScrollingEnabled = !focused
      if (focused) {
        doOnPreDraw { align() }
      }
    }
  }

  private fun updateSubmit() {
    submit.isEnabled = !busy && null != previous && code.complete
  }

  override fun onStart() {
    started = true
    presenter.attach(this, purpose)
  }

  override fun onStop() {
    started = false
    code.stopShake()
    submit.removeCallbacks(returnToLogin)
    countdown?.cancel()
    countdown = null
    presenter.detach(this)
  }

  override fun onDestroy() {
    form.clear()
  }

  override fun render(state: LoginState) {
    if (state.completed) {
      form.clear()
      submit.removeCallbacks(returnToLogin)
      submit.post(returnToLogin)
      return
    }
    busy = state.busy
    progress.isVisible = busy
    deliveryHint.isVisible = reset && state.challenge
    code.isVisible = state.challenge
    val hadChallenge = null != previous
    val wasInvalid = code.invalid
    form.render(state)
    if (previous !== state.pending) {
      previous = state.pending
      code.text?.clear()
      if (state.challenge && started) {
        code.requestFocus()
      }
    }
    // A restored error remains red, but only a new rejection should move the editor.
    if (started && hadChallenge && !wasInvalid && code.invalid) {
      code.shakeError()
    }
    updateSubmit()
    countdown?.cancel()
    countdown = context.themeHost().lifecycleScope.launch {
      while (true) {
        val remaining = state.remainingMs(SystemClock.elapsedRealtime())
        request.isEnabled = !state.busy && null != state.server && 0L == remaining
        if (0L == remaining) {
          request.setText(when {
            state.challenge -> R.string.login_resend
            reset           -> R.string.password_reset_request
            else            -> R.string.register_request
          })
          break
        }
        request.text = context.getString(R.string.login_countdown, (remaining + 999L) / 1000L)
        delay(((remaining - 1L) % 1000L + 1L).milliseconds)
      }
    }
  }
}
