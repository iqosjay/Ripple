package com.roy.android.ripple.modules.auth

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Space
import android.widget.TextView
import androidx.core.view.isVisible
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.connection.HostedServer
import com.roy.android.ripple.modules.debug.DebugActivity
import com.roy.android.ripple.modules.debug.DebugVersion
import com.roy.android.ripple.modules.settings.SettingsActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.utils.dpi

internal class LoginActivity(override val presenter: LoginPresenter, private val requestDebug: () -> Unit) :
  BaseActivity<LoginPresenter>(), LoginPresenter.View {
  override val route = RippleRoutes.LOGIN
  override val titleRes = R.string.login_title

  private lateinit var illustration: ImageView
  private lateinit var heading: TextView

  private lateinit var intro: TextView
  private val password get() = form.password
  private lateinit var register: MaterialButton
  private lateinit var server: TextView
  private lateinit var version: DebugVersion
  private lateinit var submit: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  lateinit var form: LoginForm
    private set

  override fun configureActionbar() {
    actionbar.action(R.id.bar_action, R.drawable.ic_settings, context.getString(R.string.settings_title)) {
      presentActivity(SettingsActivity())
    }
  }

  fun openDebug(activity: DebugActivity) {
    presenter.resetChallenge()
    presentActivity(activity)
  }

  fun consumeBack() = false

  override fun createBody(): View {
    val colors = context.palette()
    val padding = 24.dpi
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
      this.setImageResource(R.drawable.ic_ripple)
      this.setColorFilter(colors.primary)
      this.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
    content.addView(illustration, 80.dpi, 80.dpi)
    heading = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_HeadlineMedium)
      this.setTextColor(colors.text)
    }
    row(heading, 16)
    intro = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.setTextColor(colors.muted)
    }
    row(intro, 12)
    form = LoginForm(context, presenter, registering = false)
    form.email.input.setOnEditorActionListener { _, action, _ ->
      EditorInfo.IME_ACTION_NEXT == action && password.input.requestFocus()
    }
    row(form.email.layout, 24)
    password.input.setOnEditorActionListener { _, action, _ ->
      if (EditorInfo.IME_ACTION_DONE == action && submit.isEnabled) {
        submit.performClick()
      } else {
        false
      }
    }
    row(password.layout, 12)

    server = TextView(context).apply {
      this.gravity = Gravity.CENTER
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setTextColor(colors.muted)
    }
    row(server, 12)
    submit = rippleButton(context).apply {
      this.minHeight = 56.dpi
      this.isAllCaps = false
      this.setOnClickListener {
        presenter.signIn(password.input.text ?: "")
      }
    }
    row(submit, 20)
    register = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.register_title)
      this.setOnClickListener {
        presenter.resetChallenge()
        presentActivity(RegisterActivity(presenter))
      }
    }
    row(register, 0)
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
      this.setIndicatorColor(colors.actionIcon)
    }
    row(progress, 8)
    row(form.status, 8)
    version = DebugVersion(context, requestDebug)
    content.let {
      it.addView(Space(context), LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      it.addView(version.label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
        this.gravity = Gravity.CENTER_HORIZONTAL
      })
    }
    return ScrollView(context).apply {
      this.trackBar()
      this.setBackgroundColor(colors.surface)
      this.isFillViewport = true
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() {
    presenter.attach(this)
    presenter.resumeSignIn()?.let { value ->
      // TextView.setText(char[]) can retain its buffer. Copy into the editable before wiping it.
      password.input.setText(value.concatToString())
      value.fill('\u0000')
      form.status.let {
        it.setTextColor(context.palette().muted)
        it.setText(R.string.registration_done)
        it.isVisible = true
      }
    }
  }

  override fun onStop() {
    if (!context.themeHost().isChangingConfigurations) {
      form.clear()
    }
    version.reset()
    presenter.detach(this)
  }

  override fun onDestroy() {
    form.clear()
  }

  override fun render(state: LoginState) {
    heading.setText(R.string.app_brand)
    intro.setText(R.string.login_intro)
    register.isEnabled = !state.busy
    actionbar.actionEnabled = !state.busy
    version.label.isEnabled = !state.busy
    server.isVisible = HostedServer.EMAIL_ADDRESS != state.server
    server.text = state.server?.let { context.getString(R.string.login_endpoint, it) } ?: context.getString(R.string.login_setup)
    form.render(state)
    submit.isEnabled = !state.busy && null != state.server
    submit.setText(R.string.login_confirm)
    progress.isVisible = state.busy
  }
}
