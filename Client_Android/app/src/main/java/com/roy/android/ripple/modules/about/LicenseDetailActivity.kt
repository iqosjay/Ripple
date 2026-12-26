package com.roy.android.ripple.modules.about

import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ScrollView
import android.widget.TextView
import com.roy.android.ripple.R
import com.roy.android.ripple.base.BaseActivity
import com.roy.android.ripple.modules.theme.palette
import com.roy.android.ripple.utils.dpf
import com.roy.android.ripple.utils.dpi
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal class LicenseDetailActivity(private val notice: LicenseNotice) : BaseActivity<LicenseDetailPresenter>() {
  override val route = notice.route
  override val presenter = LicenseDetailPresenter(notice)
  override val titleRes = notice.license
  private val scope = MainScope()
  private var loading: Job? = null
  private lateinit var body: TextView

  override fun configureActionbar() {
    super.configureActionbar()
    actionbar.subtitle = context.getString(notice.component)
  }

  override fun createBody(): View {
    val colors = context.palette()
    body = TextView(context).apply {
      this.setTextColor(colors.text)
      this.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
      this.setLineSpacing(4.dpf, 1f)
      this.setPadding(16.dpi, 16.dpi, 16.dpi, 16.dpi)
      this.setTextIsSelectable(true)
    }
    return ScrollView(context).apply {
      this.trackBar()
      this.setBackgroundColor(colors.background)
      this.addView(body, MATCH_PARENT, WRAP_CONTENT)
    }
  }

  override fun onStart() {
    if (body.text.isEmpty()) {
      loading = scope.launch {
        body.text = presenter.read(context.assets) ?: context.getString(R.string.license_read_failed)
      }
    }
  }

  override fun onStop() {
    loading?.cancel()
    loading = null
  }

  override fun onDestroy() {
    scope.cancel()
  }
}
