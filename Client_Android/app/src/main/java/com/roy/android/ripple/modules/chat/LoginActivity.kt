package com.roy.android.ripple.modules.chat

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
import com.roy.android.ripple.utils.dp

internal class LoginActivity(override val presenter: ChatPresenter, private val requestDebug: () -> Unit) :
  BaseActivity<ChatPresenter>(), ChatPresenter.LoginView {
  override val route = RippleRoutes.LOGIN
  override val titleRes = R.string.app_name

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
    row(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body1)
      this.setTextColor(colors.muted)
      this.setText(R.string.login_intro)
    }, 12)

    accounts = RadioGroup(context).apply { this.orientation = RadioGroup.HORIZONTAL }
    fun choice(id: Int) = MaterialRadioButton(context).apply {
      this.id = View.generateViewId()
      this.minHeight = context.dp(48)
      this.setText(demoName(id))
      accounts.addView(this, RadioGroup.LayoutParams(0, WRAP_CONTENT, 1f))
    }
    alice = choice(1001)
    bob = choice(1002)
    accounts.setOnCheckedChangeListener { _, id -> presenter.select(if (alice.id == id) { 1001 } else { 1002 }) }
    row(accounts, 12)
    server = TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Body2)
      this.setTextColor(colors.muted)
    }
    row(server, 12)
    hint = TextView(context).apply {
      this.setText(R.string.login_instructions)
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(hint, 20)
    field = TextInputLayout(context).apply {
      this.hint = context.getString(R.string.login_code)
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
    version.reset()
    presenter.detachLogin()
  }

  override fun render(state: LoginState) {
    accounts.check(if (1001 == state.selected) { alice.id } else { bob.id })
    actionbar.actionEnabled = !state.busy
    listOf(version.label, alice, bob, resend, code).forEach { it.isEnabled = !state.busy }
    server.text = state.server?.let { context.getString(R.string.login_endpoint, it) } ?: context.getString(R.string.login_setup)
    hint.isVisible = state.challenge
    field.isVisible = state.challenge
    if (!state.challenge) {
      code.text?.clear()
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
    progress.isVisible = state.busy
    status.let {
      it.isVisible = 0 != state.status
      if (0 != state.status) {
        it.setText(state.status)
      }
    }
  }
}
