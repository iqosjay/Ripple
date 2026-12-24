package com.roy.android.ripple.modules.about

import com.roy.android.ripple.R
import com.roy.android.ripple.base.openURL
import com.roy.android.ripple.modules.settings.SettingsPage

internal class LicensesActivity : SettingsPage<LicensesPresenter>(ROUTE, LicensesPresenter(), R.string.drawer_licenses) {
  companion object {
    const val ROUTE = "licenses"
  }

  override fun rows() = presenter.entries { url -> context.openURL(context.getString(url)) }
}
