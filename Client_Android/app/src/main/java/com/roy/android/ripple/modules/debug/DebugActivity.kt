package com.roy.android.ripple.modules.debug

import android.content.DialogInterface
import android.text.InputFilter
import android.text.InputType
import android.text.method.DigitsKeyListener
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AlertDialog
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import androidx.lifecycle.lifecycleScope
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.textfield.TextInputEditText
import com.roy.android.ripple.R
import com.roy.android.ripple.RippleRoutes
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.connection.ServerSettings
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.modules.theme.rippleButton
import com.roy.android.ripple.modules.theme.rippleDialog
import com.roy.android.ripple.modules.theme.rippleEditor
import com.roy.android.ripple.modules.theme.rippleInput
import com.roy.android.ripple.modules.theme.themeHost
import com.roy.android.ripple.widgets.MenuDrawable
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

// Debug PIN: 276612. Verification runs in lib_core.
internal class DebugActivity(override val presenter: DebugPresenter) : BaseActivity<DebugPresenter>(), DebugPresenter.View {
  var onPickCA: (() -> Unit)? = null
  var onProbe: (() -> Unit)? = null
  var onLogout: (() -> Unit)? = null

  override val route = RippleRoutes.DEBUG
  override val titleRes = R.string.debug_title

  private lateinit var ip: TextInputEditText
  private lateinit var port: TextInputEditText
  private lateinit var select: MaterialButton
  private lateinit var remove: MaterialButton
  private lateinit var ca: TextView
  private lateinit var test: MaterialButton
  private lateinit var save: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  private lateinit var message: TextView
  private lateinit var done: MaterialButton
  private var rendering = false
  private var confirmation: Job? = null

  override fun configureActionbar() {
    actionbar.let {
      it.subtitle = context.getString(R.string.server_title)
      it.navigation(MenuDrawable.Icon.BACK, context.getString(R.string.back)) {
        if (!presenter.saving) {
          hideKeyboard()
          finish()
        }
      }
    }
  }

  private fun hideKeyboard() {
    val window = context.themeHost().window
    WindowCompat.getInsetsController(window, ip).hide(WindowInsetsCompat.Type.ime())
  }

  override fun createBody(): View {
    val spacing = (context.resources.displayMetrics.density * 8).toInt()
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(2 * spacing, spacing, 2 * spacing, 3 * spacing)
    }
    fun row(view: View, margin: Int = 1) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = spacing * margin
      })
    }
    fun field(label: Int, max: Int, address: Boolean): TextInputEditText {
      val container = rippleInput(context).apply {
        this.hint = context.getString(label)
      }
      val edit = rippleEditor(container.context).apply {
        this.setSingleLine()
        this.imeOptions = if (address) { EditorInfo.IME_ACTION_NEXT } else { EditorInfo.IME_ACTION_DONE }
        this.inputType = InputType.TYPE_CLASS_NUMBER
        if (address) {
          this.keyListener = DigitsKeyListener.getInstance("0123456789.")
          this.setRawInputType(InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL)
        }
        this.filters = arrayOf(InputFilter.LengthFilter(max))
        this.setOnClickListener { editor ->
          if (editor.isEnabled && editor.requestFocus()) {
            WindowCompat.getInsetsController(context.themeHost().window, editor).show(WindowInsetsCompat.Type.ime())
          }
        }
      }
      container.addView(edit, MATCH_PARENT, WRAP_CONTENT)
      row(container, 2)
      return edit
    }
    row(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyMedium)
      this.setText(if (presenter.signedIn) { R.string.debug_signed_in } else { R.string.server_intro })
    })
    ip = field(R.string.server_ip, 15, true)
    port = field(R.string.server_port, 5, false)
    listOf(ip, port).forEach { edit ->
      edit.doAfterTextChanged {
        if (!rendering) {
          presenter.edit(ip.text.toString(), port.text.toString())
        }
      }
    }
    row(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleMedium)
      this.setText(R.string.server_ca_title)
    }, 3)
    ca = TextView(context).apply {
      this.setTextIsSelectable(true)
    }
    row(ca)
    select = rippleButton(context, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
      this.setText(R.string.server_ca_choose)
      this.isVisible = null != onPickCA && !presenter.signedIn
      this.setOnClickListener {
        hideKeyboard()
        onPickCA?.invoke()
      }
    }
    row(select)
    remove = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.server_ca_remove)
      this.setOnClickListener { presenter.removeCA() }
    }
    row(remove, 0)
    test = rippleButton(context, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
      this.setText(R.string.server_test)
      this.setOnClickListener {
        hideKeyboard()
        onProbe?.invoke()
      }
    }
    row(test, 2)
    save = rippleButton(context).apply {
      this.setText(R.string.debug_save)
      this.setOnClickListener {
        hideKeyboard()
        presenter.saveAddress()
      }
    }
    row(save)
    progress = LinearProgressIndicator(context).apply {
      this.setIndicatorColor(context.palette().actionIcon)
      this.isIndeterminate = true
    }
    row(progress)
    message = TextView(context).apply {
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(message)
    done = rippleButton(context, androidx.appcompat.R.attr.borderlessButtonStyle).apply {
      this.setText(R.string.login_return)
      this.setOnClickListener { finish() }
    }
    row(done)
    return ScrollView(context).apply {
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() = presenter.attach(this)

  override fun onStop() {
    confirmation?.cancel()
    confirmation = null
    presenter.detach()
  }

  override fun confirmSwitch() {
    val host = context.themeHost()
    if (null != confirmation || host.isFinishing || host.isDestroyed) {
      return
    }
    confirmation = host.lifecycleScope.launch {
      val button = rippleDialog(context)
        .setTitle(R.string.server_title)
        .setMessage(R.string.debug_switch_prompt)
        .await()
      confirmation = null
      presenter.choiceHandled()
      if (DialogInterface.BUTTON_POSITIVE == button && !host.isFinishing && !host.isDestroyed) {
        onLogout?.invoke()
      }
    }
  }

  private suspend fun AlertDialog.Builder.await(): Int {
    val result = CompletableDeferred<Int>()
    val dialog = setNegativeButton(R.string.debug_later, null)
      .setPositiveButton(R.string.debug_sign_out) { _, button -> result.complete(button) }
      .setOnDismissListener { result.complete(DialogInterface.BUTTON_NEGATIVE) }
      .show()
    try {
      return result.await()
    } finally {
      dialog.dismiss()
    }
  }

  override fun render(settings: ServerSettings, busy: Boolean, status: Int) {
    rendering = true
    settings.let {
      if (it.ip != ip.text.toString()) {
        ip.setText(it.ip)
      }
      if (it.port != port.text.toString()) {
        port.setText(it.port)
      }
    }
    rendering = false
    ip.isEnabled = !busy
    port.isEnabled = !busy
    select.isEnabled = !busy && !presenter.signedIn
    remove.isEnabled = !busy && !presenter.signedIn
    test.isEnabled = null != onProbe && !busy
    save.isEnabled = !busy
    remove.isVisible = !presenter.signedIn && null != settings.importedFingerprint
    val label = if (null == settings.importedFingerprint) { R.string.server_ca_bundled } else { R.string.server_ca_fingerprint }
    ca.text = settings.fingerprint?.let { context.getString(label, it) } ?: context.getString(R.string.server_ca_hint)
    progress.isVisible = busy
    done.isVisible = !presenter.signedIn && R.string.debug_saved == status
    message.let {
      it.isVisible = 0 != status
      if (0 != status) {
        it.setText(status)
      }
    }
  }
}
