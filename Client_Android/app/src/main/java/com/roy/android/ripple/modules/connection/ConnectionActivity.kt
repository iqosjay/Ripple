package com.roy.android.ripple.modules.connection

import android.app.Activity
import android.text.InputFilter
import android.text.InputType
import android.text.method.DigitsKeyListener
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.isVisible
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.appbar.MaterialToolbar
import com.google.android.material.button.MaterialButton
import com.google.android.material.progressindicator.LinearProgressIndicator
import com.google.android.material.textfield.TextInputEditText
import com.google.android.material.textfield.TextInputLayout
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.settings.SettingsActivity

internal class ConnectionActivity(
  presenter: ConnectionPresenter,
  private val pickCA: () -> Unit,
  private val probe: () -> Unit
) : BaseActivity<ConnectionPresenter>("connection", presenter, R.string.app_name), ConnectionPresenter.View {
  private lateinit var ip: TextInputEditText
  private lateinit var port: TextInputEditText
  private lateinit var select: MaterialButton
  private lateinit var remove: MaterialButton
  private lateinit var ca: TextView
  private lateinit var test: MaterialButton
  private lateinit var progress: LinearProgressIndicator
  private lateinit var message: TextView
  private var rendering = false

  override fun configureToolbar(toolbar: MaterialToolbar) {
    toolbar.menu.add(R.string.settings_title).let { item ->
      item.setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
      item.setOnMenuItemClickListener {
        hideKeyboard()
        presentActivity(SettingsActivity())
        true
      }
    }
  }

  private fun hideKeyboard() {
    val window = (context as? Activity)?.window ?: return
    WindowCompat.getInsetsController(window, ip).hide(WindowInsetsCompat.Type.ime())
  }

  override fun createBody(): View {
    val spacing = (context.resources.displayMetrics.density * 8).toInt()
    val content = LinearLayout(context).apply {
      this.orientation = LinearLayout.VERTICAL
      this.setPadding(3 * spacing, spacing, 3 * spacing, 3 * spacing)
    }
    fun row(view: View, margin: Int = 1) {
      content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
        this.topMargin = spacing * margin
      })
    }
    fun field(label: Int, max: Int, address: Boolean): TextInputEditText {
      val container = TextInputLayout(context).apply {
        this.hint = context.getString(label)
      }
      val edit = TextInputEditText(container.context).apply {
        this.setSingleLine()
        this.inputType = InputType.TYPE_CLASS_NUMBER
        if (address) {
          this.keyListener = DigitsKeyListener.getInstance("0123456789.")
          this.setRawInputType(InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL)
        }
        this.filters = arrayOf(InputFilter.LengthFilter(max))
      }
      container.addView(edit, MATCH_PARENT, WRAP_CONTENT)
      row(container, 2)
      return edit
    }
    row(TextView(context).apply {
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Headline5)
      this.setText(R.string.server_title)
    })
    row(TextView(context).apply {
      this.setText(R.string.server_intro)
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
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_MaterialComponents_Subtitle1)
      this.setText(R.string.server_ca_title)
    }, 3)
    ca = TextView(context).apply {
      this.setTextIsSelectable(true)
    }
    row(ca)
    select = MaterialButton(context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
      this.setText(R.string.server_ca_choose)
      this.setOnClickListener {
        hideKeyboard()
        pickCA()
      }
    }
    row(select)
    remove = MaterialButton(context, null, com.google.android.material.R.attr.materialButtonOutlinedStyle).apply {
      this.setText(R.string.server_ca_remove)
      this.setOnClickListener { presenter.removeCA() }
    }
    row(remove, 0)
    test = MaterialButton(context).apply {
      this.setText(R.string.server_test)
      this.setOnClickListener {
        hideKeyboard()
        probe()
      }
    }
    row(test, 2)
    progress = LinearProgressIndicator(context).apply {
      this.isIndeterminate = true
    }
    row(progress)
    message = TextView(context).apply {
      this.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    row(message)
    return ScrollView(context).apply {
      this.addView(content, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() = presenter.attach(this)
  override fun onStop() = presenter.detach()

  override fun render(settings: ServerSettings, busy: Boolean, status: Int) {
    rendering = true
    if (settings.ip != ip.text.toString()) {
      ip.setText(settings.ip)
    }
    if (settings.port != port.text.toString()) {
      port.setText(settings.port)
    }
    rendering = false
    listOf(ip, port, select, remove, test).forEach { it.isEnabled = !busy }
    remove.isVisible = null != settings.fingerprint
    ca.text = settings.fingerprint?.let { context.getString(R.string.server_ca_fingerprint, it) }
      ?: context.getString(R.string.server_ca_hint)
    progress.isVisible = busy
    message.let {
      it.isVisible = 0 != status
      if (0 != status) {
        it.setText(status)
      }
    }
  }
}
